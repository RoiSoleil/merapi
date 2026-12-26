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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordMatch {
    Reserved(SyntaxKind),
    Contextual(SyntaxKind),
}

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

    pub fn tokens() -> impl Iterator<Item = SyntaxKind> {
        (0..COMPILATION_UNIT as u16).map(SyntaxKind::from_raw)
    }

    pub fn from_raw(raw: u16) -> SyntaxKind {
        assert!(raw < (__LAST as u16));
        unsafe { std::mem::transmute::<u16, SyntaxKind>(raw) }
    }

    pub fn from_keyword(text: &str) -> Option<SyntaxKind> {
        match Self::classify_keyword(text) {
            Some(KeywordMatch::Reserved(kind)) => Some(kind),
            _ => None,
        }
    }

    pub fn from_contextual_keyword(text: &str) -> Option<SyntaxKind> {
        match Self::classify_keyword(text) {
            Some(KeywordMatch::Contextual(kind)) => Some(kind),
            _ => None,
        }
    }

    pub fn classify_keyword(text: &str) -> Option<KeywordMatch> {
        match text {
            "abstract" => Some(KeywordMatch::Reserved(ABSTRACT_KW)),
            "assert" => Some(KeywordMatch::Reserved(ASSERT_KW)),
            "boolean" => Some(KeywordMatch::Reserved(BOOLEAN_KW)),
            "break" => Some(KeywordMatch::Reserved(BREAK_KW)),
            "byte" => Some(KeywordMatch::Reserved(BYTE_KW)),
            "case" => Some(KeywordMatch::Reserved(CASE_KW)),
            "catch" => Some(KeywordMatch::Reserved(CATCH_KW)),
            "char" => Some(KeywordMatch::Reserved(CHAR_KW)),
            "class" => Some(KeywordMatch::Reserved(CLASS_KW)),
            "const" => Some(KeywordMatch::Reserved(CONST_KW)),
            "continue" => Some(KeywordMatch::Reserved(CONTINUE_KW)),
            "default" => Some(KeywordMatch::Reserved(DEFAULT_KW)),
            "do" => Some(KeywordMatch::Reserved(DO_KW)),
            "double" => Some(KeywordMatch::Reserved(DOUBLE_KW)),
            "else" => Some(KeywordMatch::Reserved(ELSE_KW)),
            "enum" => Some(KeywordMatch::Reserved(ENUM_KW)),
            "extends" => Some(KeywordMatch::Reserved(EXTENDS_KW)),
            "final" => Some(KeywordMatch::Reserved(FINAL_KW)),
            "finally" => Some(KeywordMatch::Reserved(FINALLY_KW)),
            "float" => Some(KeywordMatch::Reserved(FLOAT_KW)),
            "for" => Some(KeywordMatch::Reserved(FOR_KW)),
            "goto" => Some(KeywordMatch::Reserved(GOTO_KW)),
            "if" => Some(KeywordMatch::Reserved(IF_KW)),
            "implements" => Some(KeywordMatch::Reserved(IMPLEMENTS_KW)),
            "import" => Some(KeywordMatch::Reserved(IMPORT_KW)),
            "instanceof" => Some(KeywordMatch::Reserved(INSTANCEOF_KW)),
            "int" => Some(KeywordMatch::Reserved(INT_KW)),
            "interface" => Some(KeywordMatch::Reserved(INTERFACE_KW)),
            "long" => Some(KeywordMatch::Reserved(LONG_KW)),
            "native" => Some(KeywordMatch::Reserved(NATIVE_KW)),
            "new" => Some(KeywordMatch::Reserved(NEW_KW)),
            "package" => Some(KeywordMatch::Reserved(PACKAGE_KW)),
            "private" => Some(KeywordMatch::Reserved(PRIVATE_KW)),
            "protected" => Some(KeywordMatch::Reserved(PROTECTED_KW)),
            "public" => Some(KeywordMatch::Reserved(PUBLIC_KW)),
            "return" => Some(KeywordMatch::Reserved(RETURN_KW)),
            "short" => Some(KeywordMatch::Reserved(SHORT_KW)),
            "static" => Some(KeywordMatch::Reserved(STATIC_KW)),
            "strictfp" => Some(KeywordMatch::Reserved(STRICTFP_KW)),
            "super" => Some(KeywordMatch::Reserved(SUPER_KW)),
            "switch" => Some(KeywordMatch::Reserved(SWITCH_KW)),
            "synchronized" => Some(KeywordMatch::Reserved(SYNCHRONIZED_KW)),
            "this" => Some(KeywordMatch::Reserved(THIS_KW)),
            "throw" => Some(KeywordMatch::Reserved(THROW_KW)),
            "throws" => Some(KeywordMatch::Reserved(THROWS_KW)),
            "transient" => Some(KeywordMatch::Reserved(TRANSIENT_KW)),
            "try" => Some(KeywordMatch::Reserved(TRY_KW)),
            "void" => Some(KeywordMatch::Reserved(VOID_KW)),
            "volatile" => Some(KeywordMatch::Reserved(VOLATILE_KW)),
            "while" => Some(KeywordMatch::Reserved(WHILE_KW)),
            "true" => Some(KeywordMatch::Reserved(TRUE_KW)),
            "false" => Some(KeywordMatch::Reserved(FALSE_KW)),
            "null" => Some(KeywordMatch::Reserved(NULL_KW)),
            "_" => Some(KeywordMatch::Reserved(UNDERSCORE)),
            "exports" => Some(KeywordMatch::Contextual(EXPORTS_KW)),
            "module" => Some(KeywordMatch::Contextual(MODULE_KW)),
            "open" => Some(KeywordMatch::Contextual(OPEN_KW)),
            "opens" => Some(KeywordMatch::Contextual(OPENS_KW)),
            "permits" => Some(KeywordMatch::Contextual(PERMITS_KW)),
            "provides" => Some(KeywordMatch::Contextual(PROVIDES_KW)),
            "record" => Some(KeywordMatch::Contextual(RECORD_KW)),
            "requires" => Some(KeywordMatch::Contextual(REQUIRES_KW)),
            "sealed" => Some(KeywordMatch::Contextual(SEALED_KW)),
            "to" => Some(KeywordMatch::Contextual(TO_KW)),
            "transitive" => Some(KeywordMatch::Contextual(TRANSITIVE_KW)),
            "uses" => Some(KeywordMatch::Contextual(USES_KW)),
            "value" => Some(KeywordMatch::Contextual(VALUE_KW)),
            "var" => Some(KeywordMatch::Contextual(VAR_KW)),
            "when" => Some(KeywordMatch::Contextual(WHEN_KW)),
            "with" => Some(KeywordMatch::Contextual(WITH_KW)),
            "yield" => Some(KeywordMatch::Contextual(YIELD_KW)),
            "non" => Some(KeywordMatch::Contextual(NON_KW)),
            _ => None,
        }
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
