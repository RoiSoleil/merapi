#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u16)]
#[allow(non_camel_case_types)]
pub enum SyntaxKind {
    EOF = 0,
    WHITESPACE,
    LINE_COMMENT,
    DOC_LINE_COMMENT,
    BLOCK_COMMENT,
    DOC_COMMENT,
    ERROR_TOKEN,
    IDENT,
    INT_LITERAL,
    LONG_LITERAL,
    FLOAT_LITERAL,
    DOUBLE_LITERAL,
    CHAR_LITERAL,
    STRING_LITERAL,
    TEXT_BLOCK,
    TEMPLATE_BEGIN,
    TEMPLATE_MID,
    TEMPLATE_END,

    ABSTRACT_KW,
    ASSERT_KW,
    BOOLEAN_KW,
    BREAK_KW,
    BYTE_KW,
    CASE_KW,
    CATCH_KW,
    CHAR_KW,
    CLASS_KW,
    CONST_KW,
    CONTINUE_KW,
    DEFAULT_KW,
    DO_KW,
    DOUBLE_KW,
    ELSE_KW,
    ENUM_KW,
    EXTENDS_KW,
    FINAL_KW,
    FINALLY_KW,
    FLOAT_KW,
    FOR_KW,
    GOTO_KW,
    IF_KW,
    IMPLEMENTS_KW,
    IMPORT_KW,
    INSTANCEOF_KW,
    INT_KW,
    INTERFACE_KW,
    LONG_KW,
    NATIVE_KW,
    NEW_KW,
    PACKAGE_KW,
    PRIVATE_KW,
    PROTECTED_KW,
    PUBLIC_KW,
    RETURN_KW,
    SHORT_KW,
    STATIC_KW,
    STRICTFP_KW,
    SUPER_KW,
    SWITCH_KW,
    SYNCHRONIZED_KW,
    THIS_KW,
    THROW_KW,
    THROWS_KW,
    TRANSIENT_KW,
    TRY_KW,
    VOID_KW,
    VOLATILE_KW,
    WHILE_KW,
    TRUE_KW,
    FALSE_KW,
    NULL_KW,
    UNDERSCORE,

    EXPORTS_KW,
    MODULE_KW,
    NON_SEALED_KW,
    OPEN_KW,
    OPENS_KW,
    PERMITS_KW,
    PROVIDES_KW,
    RECORD_KW,
    REQUIRES_KW,
    SEALED_KW,
    TO_KW,
    TRANSITIVE_KW,
    USES_KW,
    VALUE_KW,
    VAR_KW,
    WHEN_KW,
    WITH_KW,
    YIELD_KW,
    NON_KW,

    L_PAREN,
    R_PAREN,
    L_BRACE,
    R_BRACE,
    L_BRACK,
    R_BRACK,
    SEMICOLON,
    COMMA,
    DOT,
    ELLIPSIS,
    AT,
    COLON2,
    EQ,
    GT,
    LT,
    BANG,
    TILDE,
    QUESTION,
    COLON,
    ARROW,
    EQ2,
    LTEQ,
    GTEQ,
    NEQ,
    AMP2,
    PIPE2,
    PLUS2,
    MINUS2,
    PLUS,
    MINUS,
    STAR,
    SLASH,
    AMP,
    PIPE,
    CARET,
    PERCENT,
    SHL,
    SHR,
    USHR,
    PLUSEQ,
    MINUSEQ,
    STAREQ,
    SLASHEQ,
    AMPEQ,
    PIPEEQ,
    CARETEQ,
    PERCENTEQ,
    SHLEQ,
    SHREQ,
    USHREQ,

    COMPILATION_UNIT,
    PACKAGE_DECL,
    IMPORT_DECL,
    MODULE_DECL,
    MODULE_BODY,
    REQUIRES_DIRECTIVE,
    EXPORTS_DIRECTIVE,
    OPENS_DIRECTIVE,
    USES_DIRECTIVE,
    PROVIDES_DIRECTIVE,
    NAME,
    MODIFIERS,
    ANNOTATION,
    ANNOTATION_ARGS,
    ANNOTATION_PAIR,
    ELEMENT_VALUE_ARRAY,
    CLASS_DECL,
    INTERFACE_DECL,
    ENUM_DECL,
    RECORD_DECL,
    ANNOTATION_TYPE_DECL,
    TYPE_PARAMETERS,
    TYPE_PARAMETER,
    TYPE_BOUND,
    EXTENDS_CLAUSE,
    IMPLEMENTS_CLAUSE,
    PERMITS_CLAUSE,
    CLASS_BODY,
    ENUM_BODY,
    ENUM_CONSTANT,
    RECORD_HEADER,
    RECORD_COMPONENT,
    FIELD_DECL,
    VARIABLE_DECLARATOR,
    DIMS,
    METHOD_DECL,
    CONSTRUCTOR_DECL,
    COMPACT_CONSTRUCTOR_DECL,
    INITIALIZER,
    EMPTY_DECL,
    PARAMETER_LIST,
    PARAMETER,
    RECEIVER_PARAMETER,
    THROWS_CLAUSE,
    DEFAULT_VALUE,
    PRIMITIVE_TYPE,
    VOID_TYPE,
    CLASS_TYPE,
    ARRAY_TYPE,
    TYPE_ARGUMENTS,
    WILDCARD_TYPE,
    INTERSECTION_TYPE,
    UNION_TYPE,
    BLOCK,
    LOCAL_VAR_DECL,
    EXPR_STMT,
    IF_STMT,
    WHILE_STMT,
    DO_STMT,
    FOR_STMT,
    FOR_INIT,
    FOR_UPDATE,
    FOREACH_STMT,
    TRY_STMT,
    RESOURCE_SPEC,
    RESOURCE,
    CATCH_CLAUSE,
    CATCH_PARAMETER,
    FINALLY_CLAUSE,
    SWITCH_STMT,
    SWITCH_BLOCK,
    SWITCH_GROUP,
    SWITCH_RULE,
    SWITCH_LABEL,
    DEFAULT_LABEL,
    CASE_CONSTANT,
    CASE_PATTERN,
    GUARD,
    SYNCHRONIZED_STMT,
    RETURN_STMT,
    THROW_STMT,
    BREAK_STMT,
    CONTINUE_STMT,
    YIELD_STMT,
    ASSERT_STMT,
    EMPTY_STMT,
    LABELED_STMT,
    LITERAL,
    NAME_EXPR,
    FIELD_ACCESS,
    THIS_EXPR,
    SUPER_EXPR,
    METHOD_CALL,
    ARG_LIST,
    NEW_EXPR,
    ARRAY_CREATION_EXPR,
    DIM_EXPR,
    ARRAY_INITIALIZER,
    ARRAY_ACCESS,
    CAST_EXPR,
    PAREN_EXPR,
    LAMBDA_EXPR,
    LAMBDA_PARAMETERS,
    METHOD_REF,
    CLASS_LITERAL,
    PREFIX_EXPR,
    POSTFIX_EXPR,
    BINARY_EXPR,
    INSTANCEOF_EXPR,
    CONDITIONAL_EXPR,
    ASSIGN_EXPR,
    SWITCH_EXPR,
    TYPE_PATTERN,
    RECORD_PATTERN,
    PATTERN_LIST,
    MATCH_ALL_PATTERN,
    STRING_TEMPLATE,
    ERROR,

    #[doc(hidden)]
    __LAST,
}

use SyntaxKind::*;

impl SyntaxKind {
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            WHITESPACE | LINE_COMMENT | DOC_LINE_COMMENT | BLOCK_COMMENT | DOC_COMMENT
        )
    }

    pub fn is_comment(self) -> bool {
        matches!(
            self,
            LINE_COMMENT | DOC_LINE_COMMENT | BLOCK_COMMENT | DOC_COMMENT
        )
    }

    pub fn is_doc_comment(self) -> bool {
        matches!(self, DOC_COMMENT | DOC_LINE_COMMENT)
    }

    pub fn is_reserved_keyword(self) -> bool {
        (self as u16) >= (ABSTRACT_KW as u16) && (self as u16) <= (UNDERSCORE as u16)
    }

    pub fn is_contextual_keyword(self) -> bool {
        (self as u16) >= (EXPORTS_KW as u16) && (self as u16) <= (NON_KW as u16)
    }

    pub fn is_punct(self) -> bool {
        (self as u16) >= (L_PAREN as u16) && (self as u16) <= (USHREQ as u16)
    }

    pub fn is_literal(self) -> bool {
        matches!(
            self,
            INT_LITERAL
                | LONG_LITERAL
                | FLOAT_LITERAL
                | DOUBLE_LITERAL
                | CHAR_LITERAL
                | STRING_LITERAL
                | TEXT_BLOCK
                | TRUE_KW
                | FALSE_KW
                | NULL_KW
        )
    }

    pub fn is_token(self) -> bool {
        (self as u16) < (COMPILATION_UNIT as u16)
    }

    pub fn is_primitive_type(self) -> bool {
        matches!(
            self,
            BOOLEAN_KW | BYTE_KW | SHORT_KW | INT_KW | LONG_KW | CHAR_KW | FLOAT_KW | DOUBLE_KW
        )
    }

    pub fn from_raw(raw: u16) -> SyntaxKind {
        assert!(raw < (__LAST as u16));
        unsafe { std::mem::transmute::<u16, SyntaxKind>(raw) }
    }

    pub fn from_keyword(text: &str) -> Option<SyntaxKind> {
        let kind = match text {
            "abstract" => ABSTRACT_KW,
            "assert" => ASSERT_KW,
            "boolean" => BOOLEAN_KW,
            "break" => BREAK_KW,
            "byte" => BYTE_KW,
            "case" => CASE_KW,
            "catch" => CATCH_KW,
            "char" => CHAR_KW,
            "class" => CLASS_KW,
            "const" => CONST_KW,
            "continue" => CONTINUE_KW,
            "default" => DEFAULT_KW,
            "do" => DO_KW,
            "double" => DOUBLE_KW,
            "else" => ELSE_KW,
            "enum" => ENUM_KW,
            "extends" => EXTENDS_KW,
            "final" => FINAL_KW,
            "finally" => FINALLY_KW,
            "float" => FLOAT_KW,
            "for" => FOR_KW,
            "goto" => GOTO_KW,
            "if" => IF_KW,
            "implements" => IMPLEMENTS_KW,
            "import" => IMPORT_KW,
            "instanceof" => INSTANCEOF_KW,
            "int" => INT_KW,
            "interface" => INTERFACE_KW,
            "long" => LONG_KW,
            "native" => NATIVE_KW,
            "new" => NEW_KW,
            "package" => PACKAGE_KW,
            "private" => PRIVATE_KW,
            "protected" => PROTECTED_KW,
            "public" => PUBLIC_KW,
            "return" => RETURN_KW,
            "short" => SHORT_KW,
            "static" => STATIC_KW,
            "strictfp" => STRICTFP_KW,
            "super" => SUPER_KW,
            "switch" => SWITCH_KW,
            "synchronized" => SYNCHRONIZED_KW,
            "this" => THIS_KW,
            "throw" => THROW_KW,
            "throws" => THROWS_KW,
            "transient" => TRANSIENT_KW,
            "try" => TRY_KW,
            "void" => VOID_KW,
            "volatile" => VOLATILE_KW,
            "while" => WHILE_KW,
            "true" => TRUE_KW,
            "false" => FALSE_KW,
            "null" => NULL_KW,
            "_" => UNDERSCORE,
            _ => return None,
        };
        Some(kind)
    }

    pub fn from_contextual_keyword(text: &str) -> Option<SyntaxKind> {
        let kind = match text {
            "exports" => EXPORTS_KW,
            "module" => MODULE_KW,
            "open" => OPEN_KW,
            "opens" => OPENS_KW,
            "permits" => PERMITS_KW,
            "provides" => PROVIDES_KW,
            "record" => RECORD_KW,
            "requires" => REQUIRES_KW,
            "sealed" => SEALED_KW,
            "to" => TO_KW,
            "transitive" => TRANSITIVE_KW,
            "uses" => USES_KW,
            "value" => VALUE_KW,
            "var" => VAR_KW,
            "when" => WHEN_KW,
            "with" => WITH_KW,
            "yield" => YIELD_KW,
            "non" => NON_KW,
            _ => return None,
        };
        Some(kind)
    }

    pub fn text(self) -> Option<&'static str> {
        let text = match self {
            ABSTRACT_KW => "abstract",
            ASSERT_KW => "assert",
            BOOLEAN_KW => "boolean",
            BREAK_KW => "break",
            BYTE_KW => "byte",
            CASE_KW => "case",
            CATCH_KW => "catch",
            CHAR_KW => "char",
            CLASS_KW => "class",
            CONST_KW => "const",
            CONTINUE_KW => "continue",
            DEFAULT_KW => "default",
            DO_KW => "do",
            DOUBLE_KW => "double",
            ELSE_KW => "else",
            ENUM_KW => "enum",
            EXTENDS_KW => "extends",
            FINAL_KW => "final",
            FINALLY_KW => "finally",
            FLOAT_KW => "float",
            FOR_KW => "for",
            GOTO_KW => "goto",
            IF_KW => "if",
            IMPLEMENTS_KW => "implements",
            IMPORT_KW => "import",
            INSTANCEOF_KW => "instanceof",
            INT_KW => "int",
            INTERFACE_KW => "interface",
            LONG_KW => "long",
            NATIVE_KW => "native",
            NEW_KW => "new",
            PACKAGE_KW => "package",
            PRIVATE_KW => "private",
            PROTECTED_KW => "protected",
            PUBLIC_KW => "public",
            RETURN_KW => "return",
            SHORT_KW => "short",
            STATIC_KW => "static",
            STRICTFP_KW => "strictfp",
            SUPER_KW => "super",
            SWITCH_KW => "switch",
            SYNCHRONIZED_KW => "synchronized",
            THIS_KW => "this",
            THROW_KW => "throw",
            THROWS_KW => "throws",
            TRANSIENT_KW => "transient",
            TRY_KW => "try",
            VOID_KW => "void",
            VOLATILE_KW => "volatile",
            WHILE_KW => "while",
            TRUE_KW => "true",
            FALSE_KW => "false",
            NULL_KW => "null",
            UNDERSCORE => "_",
            EXPORTS_KW => "exports",
            MODULE_KW => "module",
            NON_SEALED_KW => "non-sealed",
            OPEN_KW => "open",
            OPENS_KW => "opens",
            PERMITS_KW => "permits",
            PROVIDES_KW => "provides",
            RECORD_KW => "record",
            REQUIRES_KW => "requires",
            SEALED_KW => "sealed",
            TO_KW => "to",
            TRANSITIVE_KW => "transitive",
            USES_KW => "uses",
            VALUE_KW => "value",
            VAR_KW => "var",
            WHEN_KW => "when",
            WITH_KW => "with",
            YIELD_KW => "yield",
            NON_KW => "non",
            L_PAREN => "(",
            R_PAREN => ")",
            L_BRACE => "{",
            R_BRACE => "}",
            L_BRACK => "[",
            R_BRACK => "]",
            SEMICOLON => ";",
            COMMA => ",",
            DOT => ".",
            ELLIPSIS => "...",
            AT => "@",
            COLON2 => "::",
            EQ => "=",
            GT => ">",
            LT => "<",
            BANG => "!",
            TILDE => "~",
            QUESTION => "?",
            COLON => ":",
            ARROW => "->",
            EQ2 => "==",
            LTEQ => "<=",
            GTEQ => ">=",
            NEQ => "!=",
            AMP2 => "&&",
            PIPE2 => "||",
            PLUS2 => "++",
            MINUS2 => "--",
            PLUS => "+",
            MINUS => "-",
            STAR => "*",
            SLASH => "/",
            AMP => "&",
            PIPE => "|",
            CARET => "^",
            PERCENT => "%",
            SHL => "<<",
            SHR => ">>",
            USHR => ">>>",
            PLUSEQ => "+=",
            MINUSEQ => "-=",
            STAREQ => "*=",
            SLASHEQ => "/=",
            AMPEQ => "&=",
            PIPEEQ => "|=",
            CARETEQ => "^=",
            PERCENTEQ => "%=",
            SHLEQ => "<<=",
            SHREQ => ">>=",
            USHREQ => ">>>=",
            _ => return None,
        };
        Some(text)
    }

    pub fn javac_name(self) -> &'static str {
        match self {
            IDENT => "<identifier>",
            EOF => "<end of input>",
            INT_LITERAL => "<integer>",
            LONG_LITERAL => "<long integer>",
            FLOAT_LITERAL => "<float>",
            DOUBLE_LITERAL => "<double>",
            CHAR_LITERAL => "<character>",
            STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN | TEMPLATE_MID | TEMPLATE_END => {
                "<string>"
            }
            ERROR_TOKEN => "<bad symbol>",
            DOT => "'.'",
            COMMA => "','",
            SEMICOLON => "';'",
            L_PAREN => "'('",
            R_PAREN => "')'",
            L_BRACK => "'['",
            R_BRACK => "']'",
            L_BRACE => "'{'",
            R_BRACE => "'}'",
            _ => match self.text() {
                Some(text) => text,
                None => "<token>",
            },
        }
    }
}

impl From<SyntaxKind> for rowan::SyntaxKind {
    fn from(kind: SyntaxKind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind as u16)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum JavaLanguage {}

impl rowan::Language for JavaLanguage {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_raw(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        kind.into()
    }
}

pub type SyntaxNode = rowan::SyntaxNode<JavaLanguage>;
pub type SyntaxToken = rowan::SyntaxToken<JavaLanguage>;
pub type SyntaxElement = rowan::SyntaxElement<JavaLanguage>;
pub type SyntaxNodeChildren = rowan::SyntaxNodeChildren<JavaLanguage>;

#[macro_export]
macro_rules! T {
    ['('] => { $crate::SyntaxKind::L_PAREN };
    [')'] => { $crate::SyntaxKind::R_PAREN };
    ['{'] => { $crate::SyntaxKind::L_BRACE };
    ['}'] => { $crate::SyntaxKind::R_BRACE };
    ['['] => { $crate::SyntaxKind::L_BRACK };
    [']'] => { $crate::SyntaxKind::R_BRACK };
    [;] => { $crate::SyntaxKind::SEMICOLON };
    [,] => { $crate::SyntaxKind::COMMA };
    [.] => { $crate::SyntaxKind::DOT };
    [...] => { $crate::SyntaxKind::ELLIPSIS };
    [@] => { $crate::SyntaxKind::AT };
    [::] => { $crate::SyntaxKind::COLON2 };
    [=] => { $crate::SyntaxKind::EQ };
    [>] => { $crate::SyntaxKind::GT };
    [<] => { $crate::SyntaxKind::LT };
    [!] => { $crate::SyntaxKind::BANG };
    [~] => { $crate::SyntaxKind::TILDE };
    [?] => { $crate::SyntaxKind::QUESTION };
    [:] => { $crate::SyntaxKind::COLON };
    [->] => { $crate::SyntaxKind::ARROW };
    [==] => { $crate::SyntaxKind::EQ2 };
    [<=] => { $crate::SyntaxKind::LTEQ };
    [>=] => { $crate::SyntaxKind::GTEQ };
    [!=] => { $crate::SyntaxKind::NEQ };
    [&&] => { $crate::SyntaxKind::AMP2 };
    [||] => { $crate::SyntaxKind::PIPE2 };
    [++] => { $crate::SyntaxKind::PLUS2 };
    [--] => { $crate::SyntaxKind::MINUS2 };
    [+] => { $crate::SyntaxKind::PLUS };
    [-] => { $crate::SyntaxKind::MINUS };
    [*] => { $crate::SyntaxKind::STAR };
    [/] => { $crate::SyntaxKind::SLASH };
    [&] => { $crate::SyntaxKind::AMP };
    [|] => { $crate::SyntaxKind::PIPE };
    [^] => { $crate::SyntaxKind::CARET };
    [%] => { $crate::SyntaxKind::PERCENT };
    [<<] => { $crate::SyntaxKind::SHL };
    [>>] => { $crate::SyntaxKind::SHR };
    [>>>] => { $crate::SyntaxKind::USHR };
    [+=] => { $crate::SyntaxKind::PLUSEQ };
    [-=] => { $crate::SyntaxKind::MINUSEQ };
    [*=] => { $crate::SyntaxKind::STAREQ };
    [/=] => { $crate::SyntaxKind::SLASHEQ };
    [&=] => { $crate::SyntaxKind::AMPEQ };
    [|=] => { $crate::SyntaxKind::PIPEEQ };
    [^=] => { $crate::SyntaxKind::CARETEQ };
    [%=] => { $crate::SyntaxKind::PERCENTEQ };
    [<<=] => { $crate::SyntaxKind::SHLEQ };
    [>>=] => { $crate::SyntaxKind::SHREQ };
    [>>>=] => { $crate::SyntaxKind::USHREQ };
}
