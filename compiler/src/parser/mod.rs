pub mod ast;

use crate::error::RozeError;
use crate::lexer::token::{Token, TokenWithLocation};
use ast::*;
use anyhow::Result;

/// The display width of a token, used to size the `^^^` underline in error
/// reports so it spans the actual offending token instead of a single
/// character. `Token` already implements `Display` with the exact text a
/// person would see in their source, so this just measures that.
fn token_len(token: &Token) -> usize {
    token.to_string().chars().count().max(1)
}

pub struct Parser {
    tokens: Vec<TokenWithLocation>,
    position: usize,
}

impl Parser {
    pub fn new(tokens: Vec<TokenWithLocation>) -> Self {
        Self { tokens, position: 0 }
    }

    fn current(&self) -> &TokenWithLocation {
        &self.tokens[self.position]
    }

    fn advance(&mut self) {
        self.position += 1;
    }

    fn check(&self, token_type: &Token) -> bool {
        std::mem::discriminant(&self.current().token) == std::mem::discriminant(token_type)
    }

    fn match_token(&mut self, token_type: &Token) -> bool {
        if self.check(token_type) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn peek_is_not(&self) -> bool {
        if self.position + 1 < self.tokens.len() {
            self.tokens[self.position + 1].token == Token::Not
        } else {
            false
        }
    }

    fn peek_token(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.position + offset).map(|t| &t.token)
    }

    fn peek_is_ident(&self) -> bool {
        matches!(self.peek_token(1), Some(Token::Identifier(_)))
    }

    fn peek_is_ident_then(&self, expected: &Token) -> bool {
        if !matches!(self.peek_token(1), Some(Token::Identifier(_))) {
            return false;
        }
        let mut idx = self.position + 2;
        while let Some(tok) = self.tokens.get(idx) {
            if matches!(tok.token, Token::Newline) {
                idx += 1;
                continue;
            }
            return std::mem::discriminant(&tok.token) == std::mem::discriminant(expected);
        }
        false
    }

    /// Builds a parse error pointing at whatever token is currently
    /// unconsumed, with the underline sized to that token's width.
    fn error(&self, message: impl Into<String>) -> anyhow::Error {
        let tok = self.current();
        RozeError::parser(message, tok.line, tok.column)
            .with_length(token_len(&tok.token))
            .into()
    }

    /// Same as `error`, but for a specific (already-consumed) token,
    /// needed when the problem is with a token we've already advanced
    /// past rather than the current one.
    fn error_at(&self, message: impl Into<String>, tok: &TokenWithLocation) -> anyhow::Error {
        RozeError::parser(message, tok.line, tok.column)
            .with_length(token_len(&tok.token))
            .into()
    }

    fn expect(&mut self, token_type: Token, message: &str) -> Result<TokenWithLocation> {
        if self.position >= self.tokens.len() {
            let (line, column) = self.tokens.last().map(|t| (t.line, t.column)).unwrap_or((1, 1));
            return Err(RozeError::parser(format!("Unexpected end of file: {}", message), line, column).into());
        }

        let current_token = self.current().clone();
        // Compare by type, not by value
        if std::mem::discriminant(&current_token.token) == std::mem::discriminant(&token_type) {
            self.advance();
            Ok(current_token)
        } else {
            Err(self.error(format!("{}: expected {}, found {}", message, token_type, current_token.token)))
        }
    }

    pub fn parse(&mut self) -> Result<Program> {
        let mut program = Program::new();

        while !self.check(&Token::EOF) {
            // Skip newlines
            while self.check(&Token::Newline) {
                self.advance();
            }

            if self.check(&Token::EOF) {
                break;
            }

            let stmt = self.parse_statement()?;
            program.statements.push(stmt);
        }

        Ok(program)
    }

    fn parse_statement(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);

        match &self.current().token {
            Token::Import => self.parse_import(),
            Token::Func => self.parse_function(),
            Token::Async => self.parse_async_function(),
            Token::Let => self.parse_let(),
            Token::Return => self.parse_return(),
            Token::LeftBrace => self.parse_block(),
            Token::If => self.parse_if(),
            Token::While => self.parse_while(),
            Token::For => self.parse_for(),
            Token::Class => self.parse_class(),
            Token::Enum => self.parse_enum(),
            Token::Match => self.parse_match(),
            Token::Trait => self.parse_trait(),
            Token::Impl => self.parse_impl(),
            Token::Extern => self.parse_extern_function(),
            Token::Unsafe => self.parse_unsafe_block(),
            Token::Comptime => self.parse_comptime_statement(),
            Token::AsmBang => self.parse_asm_statement(),
            Token::Identifier(id) if id == "asm" && self.peek_is_not() => self.parse_asm_statement(),
            Token::At | Token::Hash => self.parse_annotated_statement(),
            Token::Identifier(id) if id == "var" && self.peek_is_ident() => self.parse_let(),
            Token::Identifier(id) if id == "record" && self.peek_is_ident_then(&Token::LeftParen) => self.parse_record(),
            Token::Identifier(id) if id == "struct" && (self.peek_is_ident_then(&Token::LeftBrace) || self.peek_is_ident_then(&Token::LessThan)) => self.parse_class(),
            Token::Identifier(id) if id == "interface" && self.peek_is_ident_then(&Token::LeftBrace) => self.parse_trait(),
            Token::Identifier(id) if id == "switch" && !matches!(self.peek_token(1), Some(Token::Equals | Token::ColonEquals | Token::Semicolon | Token::Comma | Token::RightParen | Token::Dot | Token::Plus | Token::Minus | Token::Star | Token::Slash)) => self.parse_switch(),
            Token::Identifier(id) if id == "go" && matches!(self.peek_token(1), Some(Token::Identifier(_)) | Some(Token::LeftParen)) => self.parse_go_spawn(),
            _ => {
                // Parse a full expression first, then decide: if `=` or `:=`
                // follows, this is an assignment or Go-style short var decl;
                // otherwise it's an expression-statement.
                let expr = self.parse_expression()?;

                if self.check(&Token::ColonEquals) {
                    self.advance(); // consume ':='
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    let value = self.parse_expression()?;
                    let _ = self.match_token(&Token::Semicolon);
                    match expr {
                        Expression::Identifier { name, .. } => Ok(Statement::Let {
                            name,
                            type_name: None,
                            value: Box::new(value),
                            location,
                        }),
                        other => Err(self.error(format!(
                            "':=' requires a variable name on the left-hand side, found {:?}",
                            other
                        ))),
                    }
                } else if self.check(&Token::Equals) {
                    self.advance(); // consume '='
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    let value = self.parse_expression()?;
                    if self.match_token(&Token::Semicolon) {
                        // Semicolon consumed
                    }
                    match expr {
                        Expression::Identifier { name, .. } => Ok(Statement::Assign {
                            name,
                            value: Box::new(value),
                            location,
                        }),
                        Expression::FieldAccess { object, field, .. } => Ok(Statement::FieldAssign {
                            object,
                            field,
                            value: Box::new(value),
                            location,
                        }),
                        other => Err(self.error(format!(
                            "Cannot assign to this expression (only a variable name or 'object.field' can be an assignment target): {:?}",
                            other
                        ))),
                    }
                } else {
                    if self.match_token(&Token::Semicolon) {
                        // Semicolon consumed
                    }

                    Ok(Statement::Expression {
                        expr: Box::new(expr),
                        location,
                    })
                }
            }
        }
    }

    fn parse_annotation(&mut self) -> Result<crate::parser::ast::Annotation> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // consume '@'

        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected an annotation name after '@', found {}", other))),
        };

        let mut args = Vec::new();
        if self.check(&Token::LeftParen) {
            self.advance(); // consume '('
            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::RightParen) {
                    break;
                }
                match &self.current().token {
                    Token::String(s) => {
                        args.push(s.clone());
                        self.advance();
                    }
                    Token::Identifier(id) => {
                        args.push(id.clone());
                        self.advance();
                    }
                    Token::Number(n) => {
                        args.push(n.clone());
                        self.advance();
                    }
                    Token::True => {
                        args.push("true".to_string());
                        self.advance();
                    }
                    Token::False => {
                        args.push("false".to_string());
                        self.advance();
                    }
                    other => {
                        args.push(format!("{}", other));
                        self.advance();
                    }
                }
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
            if !self.check(&Token::RightParen) {
                return Err(self.error("Expected ')' after annotation arguments"));
            }
            self.advance(); // consume ')'
        }

        Ok(crate::parser::ast::Annotation {
            name,
            args,
            location,
        })
    }

    fn parse_hash_attribute(&mut self) -> Result<crate::parser::ast::Annotation> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // consume '#'
        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::LeftBracket) {
            return Err(self.error("Expected '[' after '#' for attribute (e.g. '#[repr(C)]')"));
        }
        self.advance(); // consume '['
        while self.check(&Token::Newline) {
            self.advance();
        }

        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected an attribute name in '#[...]', found {}", other))),
        };

        let mut args = Vec::new();
        if self.check(&Token::LeftParen) {
            self.advance(); // consume '('
            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::RightParen) {
                    break;
                }
                let mut arg_str = match &self.current().token {
                    Token::String(s) => {
                        let s = s.clone();
                        self.advance();
                        s
                    }
                    Token::Identifier(id) => {
                        let id = id.clone();
                        self.advance();
                        id
                    }
                    Token::Number(n) => {
                        let n = n.clone();
                        self.advance();
                        n
                    }
                    other => {
                        let s = format!("{}", other);
                        self.advance();
                        s
                    }
                };
                if self.check(&Token::LeftParen) {
                    self.advance(); // consume '('
                    let mut inner_parts = Vec::new();
                    while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                        inner_parts.push(format!("{}", self.current().token));
                        self.advance();
                    }
                    if self.check(&Token::RightParen) {
                        self.advance();
                    }
                    arg_str = format!("{}({})", arg_str, inner_parts.join(""));
                }
                args.push(arg_str);

                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
            if !self.check(&Token::RightParen) {
                return Err(self.error("Expected ')' after attribute arguments"));
            }
            self.advance(); // consume ')'
        }

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::RightBracket) {
            return Err(self.error("Expected ']' at end of attribute (e.g. '#[repr(C)]')"));
        }
        self.advance(); // consume ']'

        Ok(crate::parser::ast::Annotation {
            name,
            args,
            location,
        })
    }

    fn parse_annotated_statement(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        let mut annotations = Vec::new();

        while self.check(&Token::At) || self.check(&Token::Hash) {
            if self.check(&Token::At) {
                annotations.push(self.parse_annotation()?);
            } else if self.check(&Token::Hash) {
                annotations.push(self.parse_hash_attribute()?);
            }
            while self.check(&Token::Newline) {
                self.advance();
            }
        }

        let inner_stmt = self.parse_statement()?;
        Ok(Statement::Annotated {
            annotations,
            statement: Box::new(inner_stmt),
            location,
        })
    }

    fn parse_import(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'import'

        let path_token = self.expect(Token::String(String::new()), "Expected import path")?;
        let path = match path_token.token {
            Token::String(s) => s,
            _ => return Err(self.error_at("Invalid import path", &path_token)),
        };

        if self.check(&Token::Semicolon) {
            self.advance(); // Optional semicolon
        }

        Ok(Statement::Import { path, location })
    }

    fn parse_function(&mut self) -> Result<Statement> {
        self.parse_function_with_async(false)
    }

    fn parse_async_function(&mut self) -> Result<Statement> {
        self.advance(); // Skip 'async'
        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::Func) {
            return Err(self.error("Expected 'func' after 'async' keyword")
                .context_hint("async function declarations look like: async func name(...) -> Type { ... }"));
        }
        self.parse_function_with_async(true)
    }

    fn parse_function_with_async(&mut self, is_async: bool) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);

        // Skip 'func' token
        if self.check(&Token::Func) {
            self.advance();
        } else {
            return Err(self.error("Expected 'func' keyword"));
        }

        // Skip any whitespace/newlines
        while self.check(&Token::Newline) {
            self.advance();
        }

        // Use check for identifier type instead of expect
        if !self.check(&Token::Identifier(String::new())) {
            return Err(self.error(format!("Expected a function name, found {}", self.current().token))
                .context_hint("function declarations look like: func name(...) { ... }"));
        }

        let name_token = self.current().clone();
        let name = match &name_token.token {
            Token::Identifier(n) => n.clone(),
            _ => return Err(self.error_at("Invalid function name", &name_token)),
        };
        self.advance();

        let type_params = self.parse_type_params()?;

        // Skip newlines before parenthesis
        while self.check(&Token::Newline) {
            self.advance();
        }

        // Expect opening parenthesis
        if !self.check(&Token::LeftParen) {
            return Err(self.error("Expected '(' after function name"));
        }
        self.advance();

        let mut params = Vec::new();

        // Parse parameters
        while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
            // Skip newlines
            while self.check(&Token::Newline) {
                self.advance();
            }

            if self.check(&Token::RightParen) {
                break;
            }

            // Skip any parameter annotations (e.g. @PathVariable("id"), @RequestParam("filter"), @RequestBody, @Valid)
            while self.check(&Token::At) {
                let _ann = self.parse_annotation()?;
                while self.check(&Token::Newline) {
                    self.advance();
                }
            }

            // Get parameter name
            if !self.check(&Token::Identifier(String::new())) {
                return Err(self.error("Expected a parameter name"));
            }

            let param_token = self.current().clone();
            let param_name = match &param_token.token {
                Token::Identifier(n) => n.clone(),
                _ => return Err(self.error_at("Invalid parameter name", &param_token)),
            };
            self.advance();

            // Optional type annotation: ': Type' (Roze/TS) or 'Type' (Go-style)
            let param_type = if self.check(&Token::Colon) {
                self.advance();
                Some(self.parse_type_name()?)
            } else if self.check(&Token::Identifier(String::new())) {
                Some(self.parse_type_name()?)
            } else {
                None
            };

            params.push(FunctionParam {
                name: param_name,
                type_name: param_type,
            });

            // Skip newlines before comma
            while self.check(&Token::Newline) {
                self.advance();
            }

            if !self.check(&Token::Comma) {
                break;
            }
            self.advance(); // Skip comma
        }

        // Expect closing parenthesis
        if !self.check(&Token::RightParen) {
            return Err(self.error("Expected ')' after parameters"));
        }
        self.advance();

        // Skip newlines before an optional return type / body
        while self.check(&Token::Newline) {
            self.advance();
        }

        // Optional return type: '-> TypeName' (Roze/Rust) or 'TypeName' (Go-style)
        let return_type = if self.check(&Token::Arrow) {
            self.advance(); // Skip '->'
            while self.check(&Token::Newline) {
                self.advance();
            }
            Some(self.parse_type_name()?)
        } else if self.check(&Token::Identifier(String::new())) && !self.check(&Token::Where) {
            Some(self.parse_type_name()?)
        } else {
            None
        };

        // Parse optional where clause: where T: Trait1 + Trait2, U: Trait3
        let mut type_params = type_params;
        while self.check(&Token::Newline) {
            self.advance();
        }
        if self.check(&Token::Where) {
            self.advance(); // Skip 'where'
            loop {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let param_name = match &self.current().token {
                    Token::Identifier(n) => {
                        let name = n.clone();
                        self.advance();
                        name
                    }
                    other => return Err(self.error(format!("Expected type parameter name in where clause, found {}", other))),
                };
                if !self.check(&Token::Colon) {
                    return Err(self.error("Expected ':' after type parameter in where clause"));
                }
                self.advance(); // Skip ':'
                let mut bounds = Vec::new();
                loop {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    match &self.current().token {
                        Token::Identifier(trait_name) => {
                            bounds.push(trait_name.clone());
                            self.advance();
                        }
                        other => return Err(self.error(format!("Expected trait name in where clause, found {}", other))),
                    }
                    if self.check(&Token::Plus) {
                        self.advance(); // Skip '+'
                    } else {
                        break;
                    }
                }
                if let Some(tp) = type_params.iter_mut().find(|p| p.name == param_name) {
                    tp.bounds.extend(bounds);
                } else {
                    type_params.push(crate::parser::ast::TypeParam::with_bounds(param_name, bounds));
                }

                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        // Skip newlines before body
        while self.check(&Token::Newline) {
            self.advance();
        }

        // Parse body (should be a block)
        let body = self.parse_statement()?;

        Ok(Statement::Function {
            name,
            type_params,
            params,
            return_type,
            body: Box::new(body),
            is_async,
            location,
        })
    }

    fn parse_let(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'let'

        // Skip newlines
        while self.check(&Token::Newline) {
            self.advance();
        }

        if !self.check(&Token::Identifier(String::new())) {
            return Err(self.error("Expected a variable name after 'let'"));
        }

        let name_token = self.current().clone();
        let name = match name_token.token.clone() {
            Token::Identifier(n) => n,
            _ => return Err(self.error_at("Invalid variable name", &name_token)),
        };
        self.advance();

        let type_name = if self.check(&Token::Colon) {
            self.advance(); // Skip ':'
            while self.check(&Token::Newline) {
                self.advance();
            }
            Some(self.parse_type_name()?)
        } else if self.check(&Token::Identifier(String::new())) {
            Some(self.parse_type_name()?)
        } else {
            None
        };

        // Skip newlines
        while self.check(&Token::Newline) {
            self.advance();
        }

        if !self.check(&Token::Equals) {
            return Err(self.error("Expected '=' after variable name")
                .context_hint(format!("did you mean: let {} = ...;", name)));
        }
        self.advance();

        // Skip newlines
        while self.check(&Token::Newline) {
            self.advance();
        }

        let value = self.parse_expression()?;

        if self.check(&Token::Semicolon) {
            self.advance(); // Optional semicolon
        }

        Ok(Statement::Let {
            name,
            type_name,
            value: Box::new(value),
            location,
        })
    }

    fn parse_return(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'return'

        let value = if self.check(&Token::Semicolon) || self.check(&Token::Newline) || self.check(&Token::EOF) {
            None
        } else {
            Some(Box::new(self.parse_expression()?))
        };

        if self.check(&Token::Semicolon) {
            self.advance(); // Optional semicolon
        }

        Ok(Statement::Return { value, location })
    }

    fn parse_block(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);

        if !self.check(&Token::LeftBrace) {
            return Err(self.error("Expected '{' to start a block")
                .context_hint("if/while/function bodies need to be wrapped in { ... }"));
        }
        self.advance(); // Skip '{'

        let mut statements = Vec::new();
        let mut deferred: Vec<Statement> = Vec::new();

        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            // Skip newlines
            while self.check(&Token::Newline) {
                self.advance();
            }

            if self.check(&Token::RightBrace) || self.check(&Token::EOF) {
                break;
            }

            if matches!(&self.current().token, Token::Identifier(id) if id == "defer") {
                self.advance(); // Skip 'defer'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let d_stmt = self.parse_statement()?;
                deferred.push(d_stmt);
                continue;
            }

            let stmt = self.parse_statement()?;
            if matches!(stmt, Statement::Return { .. }) && !deferred.is_empty() {
                for d in deferred.iter().rev() {
                    statements.push(d.clone());
                }
            }
            statements.push(stmt);
        }

        if !deferred.is_empty() && !matches!(statements.last(), Some(Statement::Return { .. })) {
            for d in deferred.iter().rev() {
                statements.push(d.clone());
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error("Expected '}' to close this block")
                .context_hint("reached the end of the file while still inside a block -- check for a missing '}'"));
        }
        self.advance(); // Skip '}'

        Ok(Statement::Block { statements, location })
    }

    fn parse_if(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'if'

        while self.check(&Token::Newline) {
            self.advance();
        }

        // Condition is a plain expression; parentheses around it are optional
        // (e.g. both `if x > 0 {` and `if (x > 0) {` are accepted, since
        // parse_primary already handles a parenthesized sub-expression).
        let condition = self.parse_expression()?;

        while self.check(&Token::Newline) {
            self.advance();
        }

        let then_branch = self.parse_block()?;

        // Skip newlines before checking for 'else'
        let mut lookahead = self.position;
        while lookahead < self.tokens.len() && matches!(self.tokens[lookahead].token, Token::Newline) {
            lookahead += 1;
        }

        let else_branch = if lookahead < self.tokens.len() && matches!(self.tokens[lookahead].token, Token::Else) {
            self.position = lookahead;
            self.advance(); // Skip 'else'
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::If) {
                // 'else if ...' chains into another If statement
                Some(Box::new(self.parse_if()?))
            } else {
                Some(Box::new(self.parse_block()?))
            }
        } else {
            None
        };

        Ok(Statement::If {
            condition: Box::new(condition),
            then_branch: Box::new(then_branch),
            else_branch,
            location,
        })
    }

    fn parse_while(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'while'

        while self.check(&Token::Newline) {
            self.advance();
        }

        let condition = self.parse_expression()?;

        while self.check(&Token::Newline) {
            self.advance();
        }

        let body = self.parse_block()?;

        Ok(Statement::While {
            condition: Box::new(condition),
            body: Box::new(body),
            location,
        })
    }

    /// `for <init>; <condition>; <update> { <body> }`
    ///
    /// e.g. `for let i = 0; i < 10; i = i + 1 { println(i); }`
    ///
    /// Unlike most statements in this grammar, the semicolons here are
    /// structurally required (they're what separates the three clauses),
    /// not just an optional line-ending -- so this doesn't reuse
    /// `parse_let`/the generic assignment-statement path, both of which
    /// treat their trailing semicolon as optional.
    fn parse_for(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'for'

        while self.check(&Token::Newline) {
            self.advance();
        }

        let init = Box::new(self.parse_for_init_clause()?);

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::Semicolon) {
            return Err(self.error("Expected ';' after the for-loop's init clause")
                .context_hint("for loops look like: for let i = 0; i < 10; i = i + 1 { ... }"));
        }
        self.advance(); // Skip ';'

        while self.check(&Token::Newline) {
            self.advance();
        }

        let condition = Box::new(self.parse_expression()?);

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::Semicolon) {
            return Err(self.error("Expected ';' after the for-loop's condition")
                .context_hint("for loops look like: for let i = 0; i < 10; i = i + 1 { ... }"));
        }
        self.advance(); // Skip ';'

        while self.check(&Token::Newline) {
            self.advance();
        }

        let update = Box::new(self.parse_for_update_clause()?);

        while self.check(&Token::Newline) {
            self.advance();
        }

        let body = Box::new(self.parse_block()?);

        Ok(Statement::For {
            init,
            condition,
            update,
            body,
            location,
        })
    }

    /// `class Name { field: type, field2: type2, ... }` -- fields only,
    /// deliberately no methods/inheritance/interfaces for this first
    /// increment (see ROADMAP.md). Fields can be separated by commas,
    /// newlines, or both.
    fn parse_class(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'class'

        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected a class name after 'class', found {}", other))),
        };

        let type_params = self.parse_type_params()?;

        while self.check(&Token::Newline) {
            self.advance();
        }
        // Optional Java-style 'extends Base' / 'implements Trait1, Trait2'
        while matches!(&self.current().token, Token::Identifier(id) if id == "extends" || id == "implements") {
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            let _ = self.parse_type_name()?;
            while self.check(&Token::Comma) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let _ = self.parse_type_name()?;
            }
            while self.check(&Token::Newline) {
                self.advance();
            }
        }
        if !self.check(&Token::LeftBrace) {
            return Err(self.error(format!("Expected '{{' after class name '{}'", name)));
        }
        self.advance(); // Skip '{'
        while self.check(&Token::Newline) {
            self.advance();
        }

        let mut fields = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            // Skip any field annotations (e.g. @Autowired)
            while self.check(&Token::At) {
                let _ann = self.parse_annotation()?;
                while self.check(&Token::Newline) {
                    self.advance();
                }
            }
            if self.check(&Token::RightBrace) {
                break;
            }

            let field_name = match &self.current().token {
                Token::Identifier(n) => {
                    let n = n.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected a field name, found {}", other))),
            };

            let type_name = if self.check(&Token::Colon) {
                self.advance(); // Skip ':'
                self.parse_type_name()?
            } else if self.check(&Token::Identifier(String::new())) {
                self.parse_type_name()?
            } else {
                return Err(self.error(format!("Expected ':' or type after field name '{}'", field_name))
                    .context_hint("fields need a type, e.g. 'x: int' or 'x int;'"));
            };
            fields.push(FunctionParam { name: field_name, type_name: Some(type_name) });

            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Comma) || self.check(&Token::Semicolon) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error(format!("Expected '}}' to close class '{}'", name)));
        }
        self.advance(); // Skip '}'

        Ok(Statement::ClassDecl { name, type_params, fields, location })
    }

    fn parse_record(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'record'
        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected record name, found {}", other))),
        };
        let type_params = self.parse_type_params()?;
        self.expect(Token::LeftParen, "Expected '(' after record name")?;
        let mut fields = Vec::new();
        while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::RightParen) {
                break;
            }
            let field_name = match &self.current().token {
                Token::Identifier(n) => {
                    let n = n.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected record field name, found {}", other))),
            };
            let ty = if self.check(&Token::Colon) {
                self.advance();
                self.parse_type_name()?
            } else {
                self.parse_type_name()?
            };
            fields.push(FunctionParam { name: field_name, type_name: Some(ty) });
            if !self.match_token(&Token::Comma) {
                break;
            }
        }
        self.expect(Token::RightParen, "Expected ')' after record fields")?;
        let _ = self.match_token(&Token::Semicolon);
        Ok(Statement::ClassDecl { name, type_params, fields, location })
    }

    fn parse_switch(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'switch'
        let expr = self.parse_expression()?;
        while self.check(&Token::Newline) {
            self.advance();
        }
        self.expect(Token::LeftBrace, "Expected '{' after switch target expression")?;
        while self.check(&Token::Newline) {
            self.advance();
        }
        let mut arms = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            let arm_loc = Location::new(self.current().line, self.current().column);
            let pattern = match &self.current().token {
                Token::Identifier(id) if id == "default" => {
                    self.advance();
                    Pattern::Wildcard { location: arm_loc.clone() }
                }
                Token::Identifier(id) if id == "case" => {
                    self.advance();
                    self.parse_pattern()?
                }
                _ => self.parse_pattern()?,
            };
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Arrow) || self.check(&Token::FatArrow) {
                self.advance();
            } else {
                return Err(self.error(format!("Expected '->' or '=>' in switch arm, found {}", self.current().token)));
            }
            while self.check(&Token::Newline) {
                self.advance();
            }
            let body = if self.check(&Token::LeftBrace) {
                self.parse_block()?
            } else {
                self.parse_statement()?
            };
            arms.push(MatchArm { pattern, guard: None, body: Box::new(body), location: arm_loc });
            while self.check(&Token::Newline) {
                self.advance();
            }
            let _ = self.match_token(&Token::Comma);
        }
        self.expect(Token::RightBrace, "Expected '}' to close switch block")?;
        Ok(Statement::Match { expr: Box::new(expr), arms, location })
    }

    fn parse_go_spawn(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'go'
        let call_expr = self.parse_expression()?;
        let _ = self.match_token(&Token::Semicolon);
        let body = Statement::Block {
            statements: vec![
                Statement::Expression { expr: Box::new(call_expr), location: location.clone() },
                Statement::Return {
                    value: Some(Box::new(Expression::Number { value: "0".to_string(), location: location.clone() })),
                    location: location.clone(),
                },
            ],
            location: location.clone(),
        };
        let closure = Expression::Closure {
            params: Vec::new(),
            return_type: Some("int".to_string()),
            body: Box::new(body),
            location: location.clone(),
        };
        let spawn_call = Expression::Call {
            function: Box::new(Expression::Identifier { name: "spawn".to_string(), location: location.clone() }),
            arguments: vec![closure],
            location: location.clone(),
        };
        Ok(Statement::Expression { expr: Box::new(spawn_call), location })
    }

    fn parse_enum(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'enum'

        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected an enum name after 'enum', found {}", other))),
        };

        let type_params = self.parse_type_params()?;

        while self.check(&Token::Newline) {
            self.advance();
        }
        // Optional Java-style 'extends Base' / 'implements Trait1, Trait2'
        while matches!(&self.current().token, Token::Identifier(id) if id == "extends" || id == "implements") {
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            let _ = self.parse_type_name()?;
            while self.check(&Token::Comma) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let _ = self.parse_type_name()?;
            }
            while self.check(&Token::Newline) {
                self.advance();
            }
        }
        if !self.check(&Token::LeftBrace) {
            return Err(self.error(format!("Expected '{{' after enum name '{}'", name)));
        }
        self.advance(); // Skip '{'
        while self.check(&Token::Newline) {
            self.advance();
        }

        let mut variants = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            let variant_loc = Location::new(self.current().line, self.current().column);
            let variant_name = match &self.current().token {
                Token::Identifier(n) => {
                    let n = n.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected a variant name in enum '{}', found {}", name, other))),
            };

            let mut payload_types = Vec::new();
            if self.check(&Token::LeftParen) {
                self.advance(); // Skip '('
                while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::RightParen) {
                        break;
                    }
                    let ty = self.parse_type_name()?;
                    payload_types.push(ty);

                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::Comma) {
                        self.advance();
                    } else if !self.check(&Token::RightParen) {
                        return Err(self.error("Expected ',' or ')' in enum variant payload parameters"));
                    }
                }
                if !self.check(&Token::RightParen) {
                    return Err(self.error(format!("Expected ')' after payload types of variant '{}'", variant_name)));
                }
                self.advance(); // Skip ')'
            }

            variants.push(EnumVariant {
                name: variant_name,
                payload_types,
                location: variant_loc,
            });

            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Comma) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error(format!("Expected '}}' to close enum '{}'", name)));
        }
        self.advance(); // Skip '}'

        Ok(Statement::EnumDecl { name, type_params, variants, location })
    }

    fn parse_match(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'match'

        let expr = self.parse_expression()?;

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::LeftBrace) {
            return Err(self.error("Expected '{' after match target expression"));
        }
        self.advance(); // Skip '{'
        while self.check(&Token::Newline) {
            self.advance();
        }

        let mut arms = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            let arm_loc = Location::new(self.current().line, self.current().column);
            let pattern = self.parse_pattern()?;

            while self.check(&Token::Newline) {
                self.advance();
            }

            let guard = if self.check(&Token::If) {
                self.advance(); // Skip 'if'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                Some(Box::new(self.parse_expression()?))
            } else {
                None
            };

            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::FatArrow) {
                return Err(self.error(format!("Expected '=>' after pattern in match arm, found {}", self.current().token)));
            }
            self.advance(); // Skip '=>'
            while self.check(&Token::Newline) {
                self.advance();
            }

            let body = if self.check(&Token::LeftBrace) {
                self.parse_block()?
            } else {
                self.parse_statement()?
            };

            arms.push(MatchArm {
                pattern,
                guard,
                body: Box::new(body),
                location: arm_loc,
            });

            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Comma) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error("Expected '}' to close match block"));
        }
        self.advance(); // Skip '}'

        Ok(Statement::Match { expr: Box::new(expr), arms, location })
    }

    fn parse_trait(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'trait'

        let name = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected a trait name after 'trait', found {}", other))),
        };

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::LeftBrace) {
            return Err(self.error(format!("Expected '{{' after trait name '{}'", name)));
        }
        self.advance(); // Skip '{'
        while self.check(&Token::Newline) {
            self.advance();
        }

        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::RightBrace) {
                break;
            }
            if self.check(&Token::Type) {
                self.advance(); // Skip 'type'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let assoc_name = match &self.current().token {
                    Token::Identifier(n) => {
                        let n = n.clone();
                        self.advance();
                        n
                    }
                    other => return Err(self.error(format!("Expected associated type name after 'type', found {}", other))),
                };
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Semicolon) {
                    self.advance();
                }
                associated_types.push(assoc_name);
                continue;
            }
            let method_loc = Location::new(self.current().line, self.current().column);
            if !self.check(&Token::Func) {
                return Err(self.error(format!("Expected 'func' or 'type' in trait definition, found {}", self.current().token)));
            }
            self.advance(); // Skip 'func'

            while self.check(&Token::Newline) {
                self.advance();
            }

            let method_name = match &self.current().token {
                Token::Identifier(n) => {
                    let n = n.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected method name, found {}", other))),
            };

            while self.check(&Token::Newline) {
                self.advance();
            }

            if !self.check(&Token::LeftParen) {
                return Err(self.error("Expected '(' after method name"));
            }
            self.advance();

            let mut params = Vec::new();
            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::RightParen) {
                    break;
                }
                if !self.check(&Token::Identifier(String::new())) {
                    return Err(self.error("Expected a parameter name"));
                }
                let param_token = self.current().clone();
                let param_name = match &param_token.token {
                    Token::Identifier(n) => n.clone(),
                    _ => return Err(self.error_at("Invalid parameter name", &param_token)),
                };
                self.advance();

                let param_type = if self.check(&Token::Colon) {
                    self.advance();
                    Some(self.parse_type_name()?)
                } else if self.check(&Token::Identifier(String::new())) {
                    Some(self.parse_type_name()?)
                } else {
                    None
                };

                params.push(FunctionParam {
                    name: param_name,
                    type_name: param_type,
                });

                while self.check(&Token::Newline) {
                    self.advance();
                }
                if !self.check(&Token::Comma) {
                    break;
                }
                self.advance();
            }

            if !self.check(&Token::RightParen) {
                return Err(self.error("Expected ')' after parameters"));
            }
            self.advance();

            while self.check(&Token::Newline) {
                self.advance();
            }

            let mut return_type = None;
            if self.match_token(&Token::Arrow) {
                return_type = Some(self.parse_type_name()?);
            } else if self.check(&Token::Identifier(String::new())) {
                return_type = Some(self.parse_type_name()?);
            }
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Semicolon) {
                self.advance();
            }

            methods.push(TraitMethod {
                name: method_name,
                params,
                return_type,
                location: method_loc,
            });

            while self.check(&Token::Newline) {
                self.advance();
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error("Expected '}' to close trait definition"));
        }
        self.advance(); // Skip '}'

        Ok(Statement::TraitDecl {
            name,
            associated_types,
            methods,
            location,
        })
    }

    fn parse_impl(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'impl'

        let first_ident = match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                n
            }
            other => return Err(self.error(format!("Expected trait or class name after 'impl', found {}", other))),
        };

        let (trait_name, class_name) = if self.check(&Token::For) {
            self.advance(); // Skip 'for'
            let second_ident = match &self.current().token {
                Token::Identifier(n) => {
                    let n = n.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected class name after 'for', found {}", other))),
            };
            (Some(first_ident), second_ident)
        } else {
            (None, first_ident)
        };

        while self.check(&Token::Newline) {
            self.advance();
        }
        if !self.check(&Token::LeftBrace) {
            return Err(self.error("Expected '{' after impl declaration"));
        }
        self.advance(); // Skip '{'
        while self.check(&Token::Newline) {
            self.advance();
        }

        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::RightBrace) {
                break;
            }
            if self.check(&Token::Type) {
                self.advance(); // Skip 'type'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let assoc_name = match &self.current().token {
                    Token::Identifier(n) => {
                        let n = n.clone();
                        self.advance();
                        n
                    }
                    other => return Err(self.error(format!("Expected associated type name after 'type', found {}", other))),
                };
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if !self.check(&Token::Equals) {
                    return Err(self.error("Expected '=' after associated type name"));
                }
                self.advance(); // Skip '='
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let target_type = self.parse_type_name()?;
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Semicolon) {
                    self.advance();
                }
                associated_types.push((assoc_name, target_type));
                continue;
            }
            let method = self.parse_function()?;
            methods.push(method);
            while self.check(&Token::Newline) {
                self.advance();
            }
        }

        if !self.check(&Token::RightBrace) {
            return Err(self.error("Expected '}' to close impl block"));
        }
        self.advance(); // Skip '}'

        Ok(Statement::ImplDecl {
            trait_name,
            class_name,
            associated_types,
            methods,
            location,
        })
    }

    fn parse_extern_function(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'extern'

        while self.check(&Token::Newline) {
            self.advance();
        }

        // Optional ABI string: extern "C"
        let abi = if let Token::String(s) = &self.current().token {
            let s = s.clone();
            self.advance();
            s
        } else {
            "C".to_string()
        };

        while self.check(&Token::Newline) {
            self.advance();
        }

        if self.check(&Token::Func) {
            self.advance();
        } else {
            return Err(self.error("Expected 'func' keyword after 'extern'"));
        }

        while self.check(&Token::Newline) {
            self.advance();
        }

        if !self.check(&Token::Identifier(String::new())) {
            return Err(self.error(format!("Expected an extern function name, found {}", self.current().token)));
        }

        let name = match &self.current().token {
            Token::Identifier(n) => n.clone(),
            _ => return Err(self.error("Invalid extern function name")),
        };
        self.advance();

        while self.check(&Token::Newline) {
            self.advance();
        }

        if !self.check(&Token::LeftParen) {
            return Err(self.error("Expected '(' after function name"));
        }
        self.advance();

        let mut params = Vec::new();
        while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::RightParen) {
                break;
            }
            if !self.check(&Token::Identifier(String::new())) {
                return Err(self.error("Expected a parameter name"));
            }
            let param_name = match &self.current().token {
                Token::Identifier(n) => n.clone(),
                _ => return Err(self.error("Invalid parameter name")),
            };
            self.advance();

            let param_type = if self.check(&Token::Colon) {
                self.advance();
                Some(self.parse_type_name()?)
            } else {
                None
            };

            params.push(FunctionParam {
                name: param_name,
                type_name: param_type,
            });

            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::Comma) {
                break;
            }
            self.advance();
        }

        if !self.check(&Token::RightParen) {
            return Err(self.error("Expected ')' after parameters"));
        }
        self.advance();

        while self.check(&Token::Newline) {
            self.advance();
        }

        let return_type = if self.check(&Token::Arrow) {
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            Some(self.parse_type_name()?)
        } else {
            None
        };

        while self.check(&Token::Newline) {
            self.advance();
        }

        if self.check(&Token::Semicolon) {
            self.advance();
        }

        Ok(Statement::ExternFunction {
            abi,
            name,
            params,
            return_type,
            location,
        })
    }

    fn parse_unsafe_block(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'unsafe'
        while self.check(&Token::Newline) {
            self.advance();
        }
        let body = self.parse_block()?;
        Ok(Statement::UnsafeBlock {
            body: Box::new(body),
            location,
        })
    }

    fn parse_comptime_statement(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        self.advance(); // Skip 'comptime'
        while self.check(&Token::Newline) {
            self.advance();
        }
        if self.check(&Token::LeftBrace) {
            let body = self.parse_block()?;
            Ok(Statement::Comptime {
                statement: Box::new(body),
                location,
            })
        } else {
            let expr = self.parse_expression()?;
            if self.match_token(&Token::Semicolon) {}
            Ok(Statement::Comptime {
                statement: Box::new(Statement::Expression {
                    expr: Box::new(expr),
                    location: location.clone(),
                }),
                location,
            })
        }
    }

    fn parse_asm_statement(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);
        let asm_block = self.parse_asm_block()?;
        if self.match_token(&Token::Semicolon) {}
        Ok(Statement::Asm { asm_block, location })
    }

    fn parse_asm_expression(&mut self) -> Result<Expression> {
        let location = Location::new(self.current().line, self.current().column);
        let asm_block = self.parse_asm_block()?;
        Ok(Expression::Asm { asm_block, location })
    }

    fn parse_asm_block(&mut self) -> Result<AsmBlock> {
        let location = Location::new(self.current().line, self.current().column);
        // Consume AsmBang or (Identifier("asm") + Not)
        if self.check(&Token::AsmBang) {
            self.advance();
        } else if let Token::Identifier(id) = &self.current().token {
            if id == "asm" {
                self.advance();
                if self.check(&Token::Not) {
                    self.advance();
                } else {
                    return Err(self.error("Expected '!' after 'asm'"));
                }
            } else {
                return Err(self.error("Expected 'asm!'"));
            }
        } else {
            return Err(self.error("Expected 'asm!'"));
        }

        while self.check(&Token::Newline) {
            self.advance();
        }

        let is_brace = if self.check(&Token::LeftBrace) {
            self.advance();
            true
        } else if self.check(&Token::LeftParen) {
            self.advance();
            false
        } else {
            return Err(self.error("Expected '{' or '(' after 'asm!'"));
        };

        let closing = if is_brace { Token::RightBrace } else { Token::RightParen };
        let mut templates = Vec::new();
        let mut operands = Vec::new();

        while !self.check(&closing) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&closing) {
                break;
            }

            match &self.current().token {
                Token::String(s) => {
                    templates.push(s.clone());
                    self.advance();
                }
                Token::Identifier(ident) => {
                    let op_kind = ident.clone();
                    self.advance();
                    while self.check(&Token::Newline) {
                        self.advance();
                    }

                    match op_kind.as_str() {
                        "in" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error("Expected '(' after 'in'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let reg = self.parse_register_name()?;
                            while self.check(&Token::Newline) { self.advance(); }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after register in 'in(...)'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let expr = self.parse_expression()?;
                            operands.push(AsmOperand::In { reg, expr });
                        }
                        "out" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error("Expected '(' after 'out'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let reg = self.parse_register_name()?;
                            while self.check(&Token::Newline) { self.advance(); }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after register in 'out(...)'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let variable = self.parse_identifier_or_wildcard()?;
                            operands.push(AsmOperand::Out { reg, variable, late: false });
                        }
                        "lateout" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error("Expected '(' after 'lateout'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let reg = self.parse_register_name()?;
                            while self.check(&Token::Newline) { self.advance(); }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after register in 'lateout(...)'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let variable = self.parse_identifier_or_wildcard()?;
                            operands.push(AsmOperand::Out { reg, variable, late: true });
                        }
                        "inout" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error("Expected '(' after 'inout'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let reg = self.parse_register_name()?;
                            while self.check(&Token::Newline) { self.advance(); }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after register in 'inout(...)'"));
                            }
                            self.advance();
                            while self.check(&Token::Newline) { self.advance(); }
                            let expr = self.parse_expression()?;
                            let mut out_var = None;
                            if self.check(&Token::FatArrow) {
                                self.advance(); // consume '=>'
                                while self.check(&Token::Newline) { self.advance(); }
                                out_var = Some(self.parse_identifier_or_wildcard()?);
                            }
                            operands.push(AsmOperand::InOut { reg, expr, out_var, late: false });
                        }
                        "options" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error("Expected '(' after 'options'"));
                            }
                            self.advance();
                            let mut opts = Vec::new();
                            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                                while self.check(&Token::Newline) { self.advance(); }
                                if self.check(&Token::RightParen) { break; }
                                let opt_name = match &self.current().token {
                                    Token::Identifier(n) => n.clone(),
                                    Token::String(s) => s.clone(),
                                    other => return Err(self.error(format!("Expected option name, found {}", other))),
                                };
                                self.advance();
                                opts.push(opt_name);
                                while self.check(&Token::Newline) { self.advance(); }
                                if !self.check(&Token::Comma) { break; }
                                self.advance(); // consume ','
                            }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after options list"));
                            }
                            self.advance();
                            operands.push(AsmOperand::Options(opts));
                        }
                        "clobber" | "clobbers" | "clobber_abi" => {
                            if !self.check(&Token::LeftParen) {
                                return Err(self.error(format!("Expected '(' after '{}'", op_kind)));
                            }
                            self.advance();
                            let mut clobs = Vec::new();
                            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                                while self.check(&Token::Newline) { self.advance(); }
                                if self.check(&Token::RightParen) { break; }
                                let clob_name = match &self.current().token {
                                    Token::Identifier(n) => n.clone(),
                                    Token::String(s) => s.clone(),
                                    other => return Err(self.error(format!("Expected register/ABI name in clobber, found {}", other))),
                                };
                                self.advance();
                                clobs.push(clob_name);
                                while self.check(&Token::Newline) { self.advance(); }
                                if !self.check(&Token::Comma) { break; }
                                self.advance(); // consume ','
                            }
                            if !self.check(&Token::RightParen) {
                                return Err(self.error("Expected ')' after clobber list"));
                            }
                            self.advance();
                            operands.push(AsmOperand::Clobber(clobs));
                        }
                        other => {
                            return Err(self.error(format!("Unexpected asm operand kind '{}'. Expected 'in', 'out', 'lateout', 'inout', 'options', or 'clobber'", other)));
                        }
                    }
                }
                other => {
                    return Err(self.error(format!("Unexpected token in asm! block: {}. Expected template string or operand (in, out, options, clobber)", other)));
                }
            }

            while self.check(&Token::Newline) {
                self.advance();
            }

            if self.check(&Token::Comma) {
                self.advance(); // consume ','
            } else if !self.check(&closing) {
                // Comma is optional before closing brace/paren or if separated by newline
            }
        }

        if !self.check(&closing) {
            return Err(self.error(format!("Expected '{}' to close asm! block", closing)));
        }
        self.advance(); // consume closing brace or paren

        Ok(AsmBlock {
            templates,
            operands,
            location,
        })
    }

    fn parse_register_name(&mut self) -> Result<String> {
        match &self.current().token {
            Token::Identifier(r) => {
                let r = r.clone();
                self.advance();
                Ok(r)
            }
            Token::String(s) => {
                let s = s.clone();
                self.advance();
                Ok(s)
            }
            Token::Char(c) => {
                let s = c.to_string();
                self.advance();
                Ok(s)
            }
            other => Err(self.error(format!("Expected register name (e.g. 'rax', 'dx', 'al', reg), found {}", other))),
        }
    }

    fn parse_identifier_or_wildcard(&mut self) -> Result<String> {
        match &self.current().token {
            Token::Identifier(n) => {
                let n = n.clone();
                self.advance();
                Ok(n)
            }
            Token::Underscore => {
                self.advance();
                Ok("_".to_string())
            }
            other => Err(self.error(format!("Expected variable name or '_', found {}", other))),
        }
    }

    fn parse_pattern(&mut self) -> Result<Pattern> {
        let location = Location::new(self.current().line, self.current().column);
        match &self.current().token {
            Token::Underscore => {
                self.advance();
                Ok(Pattern::Wildcard { location })
            }
            Token::Number(n) => {
                let n = n.clone();
                self.advance();
                let start_expr = Box::new(Expression::Number { value: n, location: location.clone() });
                if self.check(&Token::DotDot) || self.check(&Token::DotDotEquals) {
                    let inclusive = self.check(&Token::DotDotEquals);
                    self.advance(); // consume '..' or '..='
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    let end_expr = match &self.current().token {
                        Token::Number(end_n) => {
                            let end_n = end_n.clone();
                            let end_loc = Location::new(self.current().line, self.current().column);
                            self.advance();
                            Box::new(Expression::Number { value: end_n, location: end_loc })
                        }
                        other => return Err(self.error(format!("Expected number at end of range pattern, found {}", other))),
                    };
                    Ok(Pattern::Range { start: start_expr, end: end_expr, inclusive, location })
                } else {
                    Ok(Pattern::Literal { expr: start_expr, location })
                }
            }
            Token::String(s) => {
                let s = s.clone();
                self.advance();
                Ok(Pattern::Literal {
                    expr: Box::new(Expression::String { value: s, location: location.clone() }),
                    location,
                })
            }
            Token::Char(c) => {
                let c = *c;
                self.advance();
                Ok(Pattern::Literal {
                    expr: Box::new(Expression::Char { value: c, location: location.clone() }),
                    location,
                })
            }
            Token::True => {
                self.advance();
                Ok(Pattern::Literal {
                    expr: Box::new(Expression::Boolean { value: true, location: location.clone() }),
                    location,
                })
            }
            Token::False => {
                self.advance();
                Ok(Pattern::Literal {
                    expr: Box::new(Expression::Boolean { value: false, location: location.clone() }),
                    location,
                })
            }
            Token::LeftParen => {
                self.advance(); // consume '('
                let mut elements = Vec::new();
                while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) { self.advance(); }
                    if self.check(&Token::RightParen) { break; }
                    elements.push(self.parse_pattern()?);
                    while self.check(&Token::Newline) { self.advance(); }
                    if self.check(&Token::Comma) {
                        self.advance();
                    } else if !self.check(&Token::RightParen) {
                        return Err(self.error("Expected ',' or ')' in tuple pattern"));
                    }
                }
                if !self.check(&Token::RightParen) {
                    return Err(self.error("Expected ')' to close tuple pattern"));
                }
                self.advance(); // consume ')'
                Ok(Pattern::Tuple { elements, location })
            }
            Token::LeftBracket => {
                self.advance(); // consume '['
                let mut prefix = Vec::new();
                let mut slice_rest: Option<Box<Pattern>> = None;
                let mut suffix = Vec::new();

                while !self.check(&Token::RightBracket) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) { self.advance(); }
                    if self.check(&Token::RightBracket) { break; }

                    if self.check(&Token::DotDot) {
                        self.advance(); // consume '..'
                        while self.check(&Token::Newline) { self.advance(); }
                        let rest_pat = if self.check(&Token::Comma) || self.check(&Token::RightBracket) {
                            Box::new(Pattern::Wildcard { location: Location::new(self.current().line, self.current().column) })
                        } else {
                            Box::new(self.parse_pattern()?)
                        };
                        slice_rest = Some(rest_pat);
                    } else if slice_rest.is_some() {
                        suffix.push(self.parse_pattern()?);
                    } else {
                        prefix.push(self.parse_pattern()?);
                    }

                    while self.check(&Token::Newline) { self.advance(); }
                    if self.check(&Token::Comma) {
                        self.advance();
                    } else if !self.check(&Token::RightBracket) {
                        return Err(self.error("Expected ',' or ']' in slice pattern"));
                    }
                }
                if !self.check(&Token::RightBracket) {
                    return Err(self.error("Expected ']' to close slice pattern"));
                }
                self.advance(); // consume ']'
                Ok(Pattern::Slice { prefix, slice_rest, suffix, location })
            }
            Token::Identifier(first_name) => {
                let first_name = first_name.clone();
                self.advance();

                // 1. Struct field destructuring: ClassName { field1, field2: pat2, ... }
                if self.check(&Token::LeftBrace) {
                    self.advance(); // consume '{'
                    let mut fields = Vec::new();
                    while !self.check(&Token::RightBrace) && !self.check(&Token::EOF) {
                        while self.check(&Token::Newline) { self.advance(); }
                        if self.check(&Token::RightBrace) { break; }

                        let field_name = match &self.current().token {
                            Token::Identifier(f) => {
                                let f = f.clone();
                                self.advance();
                                f
                            }
                            other => return Err(self.error(format!("Expected field name in struct pattern, found {}", other))),
                        };

                        while self.check(&Token::Newline) { self.advance(); }
                        let field_pat = if self.check(&Token::Colon) {
                            self.advance(); // consume ':'
                            while self.check(&Token::Newline) { self.advance(); }
                            self.parse_pattern()?
                        } else {
                            Pattern::Variable {
                                name: field_name.clone(),
                                location: Location::new(self.current().line, self.current().column),
                            }
                        };
                        fields.push((field_name, field_pat));

                        while self.check(&Token::Newline) { self.advance(); }
                        if self.check(&Token::Comma) {
                            self.advance();
                        } else if !self.check(&Token::RightBrace) {
                            return Err(self.error("Expected ',' or '}' in struct pattern"));
                        }
                    }
                    if !self.check(&Token::RightBrace) {
                        return Err(self.error("Expected '}' to close struct pattern"));
                    }
                    self.advance(); // consume '}'
                    return Ok(Pattern::Struct {
                        class_name: first_name,
                        fields,
                        location,
                    });
                }

                // 2. Enum Variant: EnumName::Variant(...) or Variant(...)
                let (enum_name, variant_name) = if self.check(&Token::ColonColon) {
                    self.advance(); // Skip '::'
                    match &self.current().token {
                        Token::Identifier(v) => {
                            let v = v.clone();
                            self.advance();
                            (Some(first_name), v)
                        }
                        other => return Err(self.error(format!("Expected variant name after '::', found {}", other))),
                    }
                } else {
                    (None, first_name)
                };

                let mut bindings = Vec::new();
                if self.check(&Token::LeftParen) {
                    self.advance(); // Skip '('
                    while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                        while self.check(&Token::Newline) {
                            self.advance();
                        }
                        if self.check(&Token::RightParen) {
                            break;
                        }
                        let p = self.parse_pattern()?;
                        bindings.push(p);

                        while self.check(&Token::Newline) {
                            self.advance();
                        }
                        if self.check(&Token::Comma) {
                            self.advance();
                        } else if !self.check(&Token::RightParen) {
                            return Err(self.error("Expected ',' or ')' in pattern bindings"));
                        }
                    }
                    if !self.check(&Token::RightParen) {
                        return Err(self.error("Expected ')' after pattern bindings"));
                    }
                    self.advance(); // Skip ')'

                    Ok(Pattern::Variant {
                        enum_name,
                        variant: variant_name,
                        bindings,
                        location,
                    })
                } else {
                    let is_upper = variant_name.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
                    if enum_name.is_some() || is_upper {
                        Ok(Pattern::Variant {
                            enum_name,
                            variant: variant_name,
                            bindings: vec![],
                            location,
                        })
                    } else {
                        Ok(Pattern::Variable {
                            name: variant_name,
                            location,
                        })
                    }
                }
            }
            other => Err(self.error(format!("Expected pattern in match arm, found {}", other))),
        }
    }

    /// The for-loop's init clause: either `let name = expr` (declares a
    /// new loop variable, scoped to the loop) or `name = expr`
    /// (reassigns an existing variable).
    fn parse_for_init_clause(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);

        if self.check(&Token::Let) {
            self.advance(); // Skip 'let'
            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::Identifier(String::new())) {
                return Err(self.error("Expected a variable name after 'let'"));
            }
            let name_token = self.current().clone();
            let name = match name_token.token.clone() {
                Token::Identifier(n) => n,
                _ => return Err(self.error_at("Invalid variable name", &name_token)),
            };
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::Equals) {
                return Err(self.error("Expected '=' after variable name"));
            }
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            let value = self.parse_expression()?;
            Ok(Statement::Let { name, type_name: None, value: Box::new(value), location })
        } else if matches!(self.current().token, Token::Identifier(_)) {
            let name = match self.current().token.clone() {
                Token::Identifier(n) => n,
                _ => unreachable!(),
            };
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::Equals) {
                return Err(self.error(format!("Expected '=' after '{}'", name)));
            }
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            let value = self.parse_expression()?;
            Ok(Statement::Assign { name, value: Box::new(value), location })
        } else {
            Err(self.error("Expected a for-loop init clause, e.g. 'let i = 0'"))
        }
    }

    /// The for-loop's update clause: always `name = expr` (e.g. `i = i + 1`).
    fn parse_for_update_clause(&mut self) -> Result<Statement> {
        let location = Location::new(self.current().line, self.current().column);

        if matches!(self.current().token, Token::Identifier(_)) {
            let name = match self.current().token.clone() {
                Token::Identifier(n) => n,
                _ => unreachable!(),
            };
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            if !self.check(&Token::Equals) {
                return Err(self.error(format!("Expected '=' after '{}'", name)));
            }
            self.advance();
            while self.check(&Token::Newline) {
                self.advance();
            }
            let value = self.parse_expression()?;
            Ok(Statement::Assign { name, value: Box::new(value), location })
        } else {
            Err(self.error("Expected a for-loop update clause, e.g. 'i = i + 1'"))
        }
    }

    fn parse_expression(&mut self) -> Result<Expression> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expression> {
        let mut left = self.parse_and()?;

        while self.check(&Token::Or) {
            let location = Location::new(self.current().line, self.current().column);
            self.advance();
            let right = self.parse_and()?;
            left = Expression::Binary {
                left: Box::new(left),
                operator: BinaryOperator::Or,
                right: Box::new(right),
                location,
            };
        }

        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expression> {
        let mut left = self.parse_comparison()?;

        while self.check(&Token::And) {
            let location = Location::new(self.current().line, self.current().column);
            self.advance();
            let right = self.parse_comparison()?;
            left = Expression::Binary {
                left: Box::new(left),
                operator: BinaryOperator::And,
                right: Box::new(right),
                location,
            };
        }

        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expression> {
        let mut left = self.parse_term()?;

        loop {
            let location = Location::new(self.current().line, self.current().column);
            let operator = match &self.current().token {
                Token::EqualsEquals => { self.advance(); Some(BinaryOperator::Equal) }
                Token::NotEquals => { self.advance(); Some(BinaryOperator::NotEqual) }
                Token::LessThan => { self.advance(); Some(BinaryOperator::LessThan) }
                Token::GreaterThan => { self.advance(); Some(BinaryOperator::GreaterThan) }
                Token::LessEqual => { self.advance(); Some(BinaryOperator::LessEqual) }
                Token::GreaterEqual => { self.advance(); Some(BinaryOperator::GreaterEqual) }
                _ => None,
            };

            if let Some(op) = operator {
                let right = self.parse_term()?;
                left = Expression::Binary {
                    left: Box::new(left),
                    operator: op,
                    right: Box::new(right),
                    location,
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expression> {
        let mut left = self.parse_factor()?;

        loop {
            let location = Location::new(self.current().line, self.current().column);
            let operator = match &self.current().token {
                Token::Plus => { self.advance(); Some(BinaryOperator::Add) }
                Token::Minus => { self.advance(); Some(BinaryOperator::Subtract) }
                _ => None,
            };

            if let Some(op) = operator {
                let right = self.parse_factor()?;
                left = Expression::Binary {
                    left: Box::new(left),
                    operator: op,
                    right: Box::new(right),
                    location,
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expression> {
        let mut left = self.parse_unary()?;

        loop {
            let location = Location::new(self.current().line, self.current().column);
            let operator = match &self.current().token {
                Token::Star => { self.advance(); Some(BinaryOperator::Multiply) }
                Token::Slash => { self.advance(); Some(BinaryOperator::Divide) }
                Token::Percent => { self.advance(); Some(BinaryOperator::Modulo) }
                _ => None,
            };

            if let Some(op) = operator {
                let right = self.parse_unary()?;
                left = Expression::Binary {
                    left: Box::new(left),
                    operator: op,
                    right: Box::new(right),
                    location,
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expression> {
        let location = Location::new(self.current().line, self.current().column);

        if self.check(&Token::Await) {
            self.advance(); // Skip 'await'
            while self.check(&Token::Newline) {
                self.advance();
            }
            let operand = self.parse_unary()?;
            return Ok(Expression::Await {
                expr: Box::new(operand),
                location,
            });
        }

        let operator = match &self.current().token {
            Token::Not => { self.advance(); Some(UnaryOperator::Not) }
            Token::Minus => { self.advance(); Some(UnaryOperator::Negate) }
            _ => None,
        };

        if let Some(op) = operator {
            let operand = self.parse_unary()?;
            Ok(Expression::Unary {
                operator: op,
                operand: Box::new(operand),
                location,
            })
        } else {
            self.parse_postfix()
        }
    }

    fn parse_type_name(&mut self) -> Result<String> {
        if self.check(&Token::Star) {
            self.advance(); // Skip '*'
            while self.check(&Token::Newline) {
                self.advance();
            }
            let kind = if self.check(&Token::Raw) {
                self.advance();
                "raw"
            } else if self.check(&Token::Const) {
                self.advance();
                "const"
            } else if self.check(&Token::Mut) {
                self.advance();
                "mut"
            } else {
                return Err(self.error("Expected 'const', 'mut', or 'raw' after '*' in pointer type (e.g. '*const T', '*mut T', '*raw u8')"));
            };
            while self.check(&Token::Newline) {
                self.advance();
            }
            let pointee_type = self.parse_type_name()?;
            return Ok(format!("*{} {}", kind, pointee_type));
        }

        if self.check(&Token::Func) {
            self.advance(); // Skip 'func'
            if !self.check(&Token::LeftParen) {
                return Err(self.error("Expected '(' after 'func' in function type"));
            }
            self.advance(); // Skip '('

            let mut param_types = Vec::new();
            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::RightParen) {
                    break;
                }
                param_types.push(self.parse_type_name()?);
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }

            if !self.check(&Token::RightParen) {
                return Err(self.error("Expected ')' in function type"));
            }
            self.advance(); // Skip ')'

            while self.check(&Token::Newline) {
                self.advance();
            }

            let ret_type = if self.check(&Token::Arrow) {
                self.advance();
                while self.check(&Token::Newline) {
                    self.advance();
                }
                self.parse_type_name()?
            } else {
                "void".to_string()
            };

            return Ok(format!("func({}) -> {}", param_types.join(", "), ret_type));
        }

        let base_name = match &self.current().token {
            Token::Identifier(t) => {
                let name = t.clone();
                self.advance();
                name
            }
            other => return Err(self.error(format!("Expected a type name, found {}", other))),
        };

        if self.check(&Token::LessThan) {
            self.advance(); // Skip '<'
            let mut params = Vec::new();
            while !self.check(&Token::GreaterThan) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                let inner = self.parse_type_name()?;
                params.push(inner);
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
            if !self.check(&Token::GreaterThan) {
                return Err(self.error("Expected '>' to close generic type arguments"));
            }
            self.advance(); // Skip '>'
            Ok(format!("{}<{}>", base_name, params.join(", ")))
        } else {
            Ok(base_name)
        }
    }

    fn parse_type_params(&mut self) -> Result<Vec<crate::parser::ast::TypeParam>> {
        if !self.check(&Token::LessThan) {
            return Ok(Vec::new());
        }
        self.advance(); // Skip '<'
        let mut params = Vec::new();
        while !self.check(&Token::GreaterThan) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::GreaterThan) {
                break;
            }
            let name = match &self.current().token {
                Token::Identifier(name) => {
                    let n = name.clone();
                    self.advance();
                    n
                }
                other => return Err(self.error(format!("Expected type parameter name, found {}", other))),
            };
            let mut bounds = Vec::new();
            if self.check(&Token::Colon) {
                self.advance(); // Skip ':'
                loop {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    match &self.current().token {
                        Token::Identifier(trait_name) => {
                            bounds.push(trait_name.clone());
                            self.advance();
                        }
                        other => return Err(self.error(format!("Expected trait name after ':', found {}", other))),
                    }
                    if self.check(&Token::Plus) {
                        self.advance(); // Skip '+'
                    } else {
                        break;
                    }
                }
            }
            params.push(crate::parser::ast::TypeParam::with_bounds(name, bounds));
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        if !self.check(&Token::GreaterThan) {
            return Err(self.error("Expected '>' to close type parameters"));
        }
        self.advance(); // Skip '>'
        Ok(params)
    }

    fn parse_type_args(&mut self) -> Result<Vec<String>> {
        if !self.check(&Token::LessThan) {
            return Ok(Vec::new());
        }
        self.advance(); // Skip '<'
        let mut args = Vec::new();
        while !self.check(&Token::GreaterThan) && !self.check(&Token::EOF) {
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::GreaterThan) {
                break;
            }
            args.push(self.parse_type_name()?);
            while self.check(&Token::Newline) {
                self.advance();
            }
            if self.check(&Token::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        if !self.check(&Token::GreaterThan) {
            return Err(self.error("Expected '>' to close type arguments"));
        }
        self.advance(); // Skip '>'
        Ok(args)
    }

    /// Wraps `parse_primary` with zero or more trailing `.field`
    /// accesses (e.g. `a.b.c`) or `?` error-propagation try operators (e.g. `f()?`).
    fn parse_postfix(&mut self) -> Result<Expression> {
        let mut expr = self.parse_primary()?;

        loop {
            if self.check(&Token::Dot) {
                let location = Location::new(self.current().line, self.current().column);
                self.advance(); // Skip '.'

                let member = match &self.current().token {
                    Token::Identifier(name) => {
                        let name = name.clone();
                        self.advance();
                        name
                    }
                    other => return Err(self.error(format!("Expected an identifier after '.', found {}", other))),
                };

                if self.check(&Token::LeftParen) {
                    self.advance(); // Skip '('
                    let mut args = Vec::new();
                    while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                        while self.check(&Token::Newline) {
                            self.advance();
                        }
                        if self.check(&Token::RightParen) {
                            break;
                        }
                        args.push(self.parse_expression()?);
                        while self.check(&Token::Newline) {
                            self.advance();
                        }
                        if !self.check(&Token::Comma) {
                            break;
                        }
                        self.advance();
                    }
                    if !self.check(&Token::RightParen) {
                        return Err(self.error("Expected ')' after method call arguments"));
                    }
                    self.advance(); // Skip ')'

                    expr = Expression::MethodCall {
                        object: Box::new(expr),
                        method: member,
                        arguments: args,
                        location,
                    };
                } else {
                    expr = Expression::FieldAccess {
                        object: Box::new(expr),
                        field: member,
                        location,
                    };
                }
            } else if self.check(&Token::Question) {
                let location = Location::new(self.current().line, self.current().column);
                self.advance(); // Skip '?'
                expr = Expression::Try {
                    expr: Box::new(expr),
                    location,
                };
            } else if self.check(&Token::LeftParen) {
                let location = Location::new(self.current().line, self.current().column);
                self.advance(); // Skip '('
                let mut args = Vec::new();
                while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::RightParen) {
                        break;
                    }
                    args.push(self.parse_expression()?);
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if !self.check(&Token::Comma) {
                        break;
                    }
                    self.advance();
                }
                if !self.check(&Token::RightParen) {
                    return Err(self.error("Expected ')' after function call arguments"));
                }
                self.advance(); // Skip ')'
                expr = Expression::Call {
                    function: Box::new(expr),
                    arguments: args,
                    location,
                };
            } else if let Expression::Identifier { ref name, location: ref id_loc } = expr {
                if self.check(&Token::LessThan) {
                    let saved_pos = self.position;
                    let fn_name = name.clone();
                    let fn_loc = id_loc.clone();
                    if let Ok(type_args) = self.parse_type_args() {
                        if !type_args.is_empty() && self.check(&Token::LeftParen) {
                            self.advance(); // Skip '('
                            let mut args = Vec::new();
                            let mut parse_ok = true;
                            while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                                while self.check(&Token::Newline) {
                                    self.advance();
                                }
                                if self.check(&Token::RightParen) {
                                    break;
                                }
                                match self.parse_expression() {
                                    Ok(arg) => args.push(arg),
                                    Err(_) => {
                                        parse_ok = false;
                                        break;
                                    }
                                }
                                while self.check(&Token::Newline) {
                                    self.advance();
                                }
                                if !self.check(&Token::Comma) {
                                    break;
                                }
                                self.advance();
                            }
                            if parse_ok && self.check(&Token::RightParen) {
                                self.advance(); // Skip ')'
                                expr = Expression::GenericCall {
                                    function: fn_name,
                                    type_args,
                                    arguments: args,
                                    location: fn_loc,
                                };
                                continue;
                            }
                        }
                    }
                    self.position = saved_pos;
                    break;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expression> {
        let location = Location::new(self.current().line, self.current().column);

        // Clone the current token to avoid borrow issues
        let current_token = self.current().clone();

        match current_token.token {
            Token::Number(n) => {
                self.advance();
                Ok(Expression::Number {
                    value: n,
                    location,
                })
            }
            Token::Char(c) => {
                self.advance();
                Ok(Expression::Char {
                    value: c,
                    location,
                })
            }
            Token::String(s) => {
                self.advance();
                Ok(Expression::String {
                    value: s,
                    location,
                })
            }
            Token::True => {
                self.advance();
                Ok(Expression::Boolean {
                    value: true,
                    location,
                })
            }
            Token::False => {
                self.advance();
                Ok(Expression::Boolean {
                    value: false,
                    location,
                })
            }
            Token::Null => {
                self.advance();
                Ok(Expression::Null { location })
            }
            Token::New => {
                self.advance();
                let class_name = match &self.current().token {
                    Token::Identifier(n) => {
                        let n = n.clone();
                        self.advance();
                        n
                    }
                    other => return Err(self.error(format!("Expected a class name after 'new', found {}", other))),
                };

                let type_args = self.parse_type_args()?;

                if !self.check(&Token::LeftParen) {
                    return Err(self.error(format!("Expected '(' after 'new {}'", class_name)));
                }
                self.advance(); // Skip '('

                let mut args = Vec::new();
                while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::RightParen) {
                        break;
                    }
                    let arg = self.parse_expression()?;
                    args.push(arg);
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if !self.check(&Token::Comma) {
                        break;
                    }
                    self.advance(); // Skip comma
                }

                if !self.check(&Token::RightParen) {
                    return Err(self.error(format!("Expected ')' after arguments to 'new {}(...)'", class_name)));
                }
                self.advance(); // Skip ')'

                Ok(Expression::New { class_name, type_args, arguments: args, location })
            }
            Token::Underscore => {
                self.advance();
                Ok(Expression::Identifier {
                    name: "_".to_string(),
                    location,
                })
            }
            Token::This => {
                self.advance();
                Ok(Expression::Identifier {
                    name: "this".to_string(),
                    location,
                })
            }
            Token::AsmBang => self.parse_asm_expression(),
            Token::Identifier(ref name) if name == "asm" && self.peek_is_not() => self.parse_asm_expression(),
            Token::Identifier(name) => {
                self.advance();

                // Check for :: (e.g. Shape::Circle(r) or Shape::Point)
                if self.check(&Token::ColonColon) {
                    self.advance(); // Skip '::'
                    let variant = match &self.current().token {
                        Token::Identifier(v) => {
                            let v = v.clone();
                            self.advance();
                            v
                        }
                        other => return Err(self.error(format!("Expected variant name after '::', found {}", other))),
                    };

                    let mut args = Vec::new();
                    if self.check(&Token::LeftParen) {
                        self.advance(); // Skip '('
                        while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                            while self.check(&Token::Newline) {
                                self.advance();
                            }
                            if self.check(&Token::RightParen) {
                                break;
                            }
                            let arg = self.parse_expression()?;
                            args.push(arg);
                            while self.check(&Token::Newline) {
                                self.advance();
                            }
                            if !self.check(&Token::Comma) {
                                break;
                            }
                            self.advance(); // Skip comma
                        }
                        if !self.check(&Token::RightParen) {
                            return Err(self.error(format!("Expected ')' after arguments to '{}::{}'", name, variant)));
                        }
                        self.advance(); // Skip ')'
                    }

                    Ok(Expression::EnumConstruct {
                        enum_name: Some(name),
                        variant,
                        arguments: args,
                        location,
                    })
                } else if self.check(&Token::LeftParen) {
                    self.advance();
                    let mut args = Vec::new();
                    while !self.check(&Token::RightParen) && !self.check(&Token::EOF) {
                        // Skip newlines
                        while self.check(&Token::Newline) {
                            self.advance();
                        }

                        if self.check(&Token::RightParen) {
                            break;
                        }

                        let arg = self.parse_expression()?;
                        args.push(arg);

                        // Skip newlines before comma
                        while self.check(&Token::Newline) {
                            self.advance();
                        }

                        if !self.check(&Token::Comma) {
                            break;
                        }
                        self.advance(); // Skip comma
                    }

                    if !self.check(&Token::RightParen) {
                        return Err(self.error(format!("Expected ')' after arguments to '{}(...)'", name)));
                    }
                    self.advance(); // Skip ')'

                    Ok(Expression::Call {
                        function: Box::new(Expression::Identifier {
                            name: name.clone(),
                            location: location.clone(),
                        }),
                        arguments: args,
                        location,
                    })
                } else {
                    Ok(Expression::Identifier {
                        name,
                        location,
                    })
                }
            }
            Token::LeftParen => {
                self.advance();
                let expr = self.parse_expression()?;
                if !self.check(&Token::RightParen) {
                    return Err(self.error("Expected ')' to close this parenthesized expression"));
                }
                self.advance();
                Ok(expr)
            }
            Token::Or | Token::Pipe => {
                self.parse_closure(location)
            }
            Token::Unsafe => {
                self.advance(); // Skip 'unsafe'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::LeftBrace) {
                    self.advance(); // Skip '{'
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    let expr = self.parse_expression()?;
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if !self.check(&Token::RightBrace) {
                        return Err(self.error("Expected '}' after unsafe expression"));
                    }
                    self.advance(); // Skip '}'
                    Ok(Expression::Unsafe {
                        expr: Box::new(expr),
                        location,
                    })
                } else {
                    let expr = self.parse_expression()?;
                    Ok(Expression::Unsafe {
                        expr: Box::new(expr),
                        location,
                    })
                }
            }
            Token::Comptime => {
                self.advance(); // Skip 'comptime'
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::LeftBrace) {
                    let block = self.parse_block()?;
                    Ok(Expression::ComptimeBlock {
                        block: Box::new(block),
                        location,
                    })
                } else {
                    let expr = self.parse_expression()?;
                    Ok(Expression::Comptime {
                        expr: Box::new(expr),
                        location,
                    })
                }
            }
            Token::LeftBracket => {
                self.advance(); // Skip '['
                let mut elements = Vec::new();
                while !self.check(&Token::RightBracket) && !self.check(&Token::EOF) {
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::RightBracket) {
                        break;
                    }
                    elements.push(self.parse_expression()?);
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    if self.check(&Token::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                if !self.check(&Token::RightBracket) {
                    return Err(self.error("Expected ']' after list elements"));
                }
                self.advance(); // Skip ']'

                let mut stmts = Vec::new();
                let list_var = format!("__list_lit_{}_{}", location.line, location.column);
                stmts.push(Statement::Let {
                    name: list_var.clone(),
                    type_name: None,
                    value: Box::new(Expression::Call {
                        function: Box::new(Expression::Identifier { name: "list_new".to_string(), location: location.clone() }),
                        arguments: vec![],
                        location: location.clone(),
                    }),
                    location: location.clone(),
                });
                for el in elements {
                    stmts.push(Statement::Expression {
                        expr: Box::new(Expression::Call {
                            function: Box::new(Expression::Identifier { name: "list_push".to_string(), location: location.clone() }),
                            arguments: vec![
                                Expression::Identifier { name: list_var.clone(), location: location.clone() },
                                el,
                            ],
                            location: location.clone(),
                        }),
                        location: location.clone(),
                    });
                }
                stmts.push(Statement::Return {
                    value: Some(Box::new(Expression::Identifier { name: list_var, location: location.clone() })),
                    location: location.clone(),
                });
                Ok(Expression::Call {
                    function: Box::new(Expression::Closure {
                        params: vec![],
                        return_type: Some("list".to_string()),
                        body: Box::new(Statement::Block { statements: stmts, location: location.clone() }),
                        location: location.clone(),
                    }),
                    arguments: vec![],
                    location,
                })
            }
            Token::Error => {
                Err(RozeError::lexer("Unrecognized character", current_token.line, current_token.column).into())
            }
            other => {
                Err(RozeError::parser(format!("Unexpected token: {}", other), current_token.line, current_token.column)
                    .with_length(token_len(&other))
                    .into())
            }
        }
    }

    fn parse_closure(&mut self, location: Location) -> Result<Expression> {
        let mut params = Vec::new();

        if self.check(&Token::Or) {
            // Empty parameter list: ||
            self.advance(); // Skip '||'
        } else if self.check(&Token::Pipe) {
            self.advance(); // Skip opening '|'

            while !self.check(&Token::Pipe) && !self.check(&Token::EOF) {
                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Pipe) {
                    break;
                }

                let param_name = match &self.current().token {
                    Token::Identifier(name) => name.clone(),
                    other => return Err(self.error(format!("Expected parameter name in closure, found {}", other))),
                };
                self.advance();

                let param_type = if self.check(&Token::Colon) {
                    self.advance(); // Skip ':'
                    while self.check(&Token::Newline) {
                        self.advance();
                    }
                    Some(self.parse_type_name()?)
                } else {
                    None
                };

                params.push(FunctionParam {
                    name: param_name,
                    type_name: param_type,
                });

                while self.check(&Token::Newline) {
                    self.advance();
                }
                if self.check(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }

            if !self.check(&Token::Pipe) {
                return Err(self.error("Expected '|' to close closure parameters"));
            }
            self.advance(); // Skip closing '|'
        }

        while self.check(&Token::Newline) {
            self.advance();
        }

        let return_type = if self.check(&Token::Arrow) {
            self.advance(); // Skip '->'
            while self.check(&Token::Newline) {
                self.advance();
            }
            Some(self.parse_type_name()?)
        } else {
            None
        };

        while self.check(&Token::Newline) {
            self.advance();
        }

        let body = if self.check(&Token::LeftBrace) {
            Box::new(self.parse_block()?)
        } else {
            let expr = self.parse_expression()?;
            Box::new(Statement::Return {
                value: Some(Box::new(expr)),
                location: location.clone(),
            })
        };

        Ok(Expression::Closure {
            params,
            return_type,
            body,
            location,
        })
    }
}

/// Small ergonomic helper so error sites can chain `.context_hint(...)`
/// straight onto `self.error(...)` without unwrapping and re-wrapping the
/// `anyhow::Error` by hand.
trait WithHint {
    fn context_hint(self, hint: impl Into<String>) -> Self;
}

impl WithHint for anyhow::Error {
    fn context_hint(self, hint: impl Into<String>) -> Self {
        match self.downcast::<RozeError>() {
            Ok(roze_err) => roze_err.with_hint(hint).into(),
            Err(other) => other,
        }
    }
}

pub fn parse(tokens: Vec<TokenWithLocation>) -> Result<Program> {
    let mut parser = Parser::new(tokens);
    parser.parse()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    fn parse_source(src: &str) -> Result<Program> {
        parse(tokenize(src))
    }

    #[test]
    fn parses_a_simple_function() {
        let program = parse_source("func main() { println(\"hi\"); }").unwrap();
        assert_eq!(program.statements.len(), 1);
        match &program.statements[0] {
            Statement::Function { name, params, return_type, .. } => {
                assert_eq!(name, "main");
                assert!(params.is_empty());
                assert!(return_type.is_none());
            }
            other => panic!("expected a Function statement, got {:?}", other),
        }
    }

    #[test]
    fn parses_typed_params_and_return_type() {
        let program = parse_source("func add(a: int, b: int) -> int { return a + b; }").unwrap();
        match &program.statements[0] {
            Statement::Function { params, return_type, .. } => {
                assert_eq!(params.len(), 2);
                assert_eq!(params[0].type_name.as_deref(), Some("int"));
                assert_eq!(return_type.as_deref(), Some("int"));
            }
            other => panic!("expected a Function statement, got {:?}", other),
        }
    }

    #[test]
    fn parses_if_else_if_else_chain() {
        let program = parse_source(
            "func f() { if a { } else if b { } else { } }"
        ).unwrap();
        let body = match &program.statements[0] {
            Statement::Function { body, .. } => body.as_ref(),
            _ => panic!("expected a function"),
        };
        let inner = match body {
            Statement::Block { statements, .. } => &statements[0],
            _ => panic!("expected a block body"),
        };
        match inner {
            Statement::If { else_branch, .. } => {
                match else_branch.as_deref() {
                    Some(Statement::If { else_branch: inner_else, .. }) => {
                        assert!(inner_else.is_some(), "expected a final 'else' block");
                    }
                    other => panic!("expected the else-branch to be another If (else-if), got {:?}", other),
                }
            }
            other => panic!("expected an If statement, got {:?}", other),
        }
    }

    #[test]
    fn parses_while_loop() {
        let program = parse_source("func f() { while x < 10 { x = x + 1; } }").unwrap();
        let body = match &program.statements[0] {
            Statement::Function { body, .. } => body.as_ref(),
            _ => panic!("expected a function"),
        };
        match body {
            Statement::Block { statements, .. } => {
                assert!(matches!(statements[0], Statement::While { .. }));
            }
            _ => panic!("expected a block body"),
        }
    }

    #[test]
    fn parses_for_loop_clauses() {
        let program = parse_source("func f() { for let i = 0; i < 5; i = i + 1 { } }").unwrap();
        let body = match &program.statements[0] {
            Statement::Function { body, .. } => body.as_ref(),
            _ => panic!("expected a function"),
        };
        let for_stmt = match body {
            Statement::Block { statements, .. } => &statements[0],
            _ => panic!("expected a block body"),
        };
        match for_stmt {
            Statement::For { init, update, .. } => {
                assert!(matches!(init.as_ref(), Statement::Let { .. }));
                assert!(matches!(update.as_ref(), Statement::Assign { .. }));
            }
            other => panic!("expected a For statement, got {:?}", other),
        }
    }

    #[test]
    fn parses_assignment() {
        let program = parse_source("func f() { x = 5; }").unwrap();
        let body = match &program.statements[0] {
            Statement::Function { body, .. } => body.as_ref(),
            _ => panic!("expected a function"),
        };
        match body {
            Statement::Block { statements, .. } => {
                assert!(matches!(statements[0], Statement::Assign { .. }));
            }
            _ => panic!("expected a block body"),
        }
    }

    #[test]
    fn parses_import_with_and_without_semicolon() {
        assert!(parse_source("import \"core\";").is_ok());
        assert!(parse_source("import \"core\"").is_ok());
    }

    #[test]
    fn unclosed_block_is_an_error() {
        let result = parse_source("func main() { println(\"hi\");");
        assert!(result.is_err());
    }

    #[test]
    fn missing_return_type_after_arrow_is_an_error() {
        let result = parse_source("func f() -> { }");
        assert!(result.is_err());
    }

    #[test]
    fn unexpected_token_is_an_error() {
        let result = parse_source("func f() { let x = 5 @ 3; }");
        assert!(result.is_err());
    }
}
