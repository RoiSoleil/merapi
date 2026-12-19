use std::borrow::Cow;

use merapi_span::{TextRange, TextSize};

use crate::SyntaxKind::{self, *};
use crate::literals;
use crate::{SyntaxElement, SyntaxNode, SyntaxNodeChildren, SyntaxToken};

pub trait AstNode: Sized {
    fn can_cast(kind: SyntaxKind) -> bool;
    fn cast(node: SyntaxNode) -> Option<Self>;
    fn syntax(&self) -> &SyntaxNode;
}

pub struct AstChildren<N> {
    node: SyntaxNode,
    inner: SyntaxNodeChildren,
    next_index: usize,
    _marker: std::marker::PhantomData<N>,
}

fn remaining_children<N: AstNode>(node: &SyntaxNode, from: usize) -> usize {
    if from == usize::MAX {
        return 0;
    }
    node.green()
        .children()
        .skip(from)
        .filter(|child| {
            matches!(child, rowan::NodeOrToken::Node(_))
                && N::can_cast(SyntaxKind::from_raw(child.kind().0))
        })
        .count()
}

impl<N: AstNode> Iterator for AstChildren<N> {
    type Item = N;

    fn next(&mut self) -> Option<N> {
        for node in self.inner.by_ref() {
            if N::can_cast(node.kind()) {
                self.next_index = node.index() + 1;
                return N::cast(node);
            }
        }
        self.next_index = usize::MAX;
        None
    }

    fn count(self) -> usize {
        remaining_children::<N>(&self.node, self.next_index)
    }

    fn last(self) -> Option<N> {
        if self.next_index == usize::MAX {
            return None;
        }
        let green = self.node.green();
        let mut offset = self.node.text_range().start();
        let mut last = None;
        for (index, element) in green.children().enumerate() {
            let len = element.text_len();
            if index >= self.next_index && matches!(element, rowan::NodeOrToken::Node(_)) {
                let kind = SyntaxKind::from_raw(element.kind().0);
                if N::can_cast(kind) {
                    last = Some((index, kind, offset, len));
                }
            }
            offset += len;
        }
        let (index, kind, start, len) = last?;
        child_node_at(&self.node, index, kind, start, len)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = remaining_children::<N>(&self.node, self.next_index);
        (remaining, Some(remaining))
    }
}

fn child<N: AstNode>(node: &SyntaxNode) -> Option<N> {
    node.first_child_by_kind(&N::can_cast).and_then(N::cast)
}

fn children<N: AstNode>(node: &SyntaxNode) -> AstChildren<N> {
    AstChildren {
        node: node.clone(),
        inner: node.children(),
        next_index: 0,
        _marker: std::marker::PhantomData,
    }
}

fn child_element_at(
    node: &SyntaxNode,
    index: usize,
    kind: SyntaxKind,
    start: TextSize,
    len: TextSize,
) -> Option<SyntaxElement> {
    if u32::from(len) > 0 {
        let range = TextRange::at(start, len);
        if let Some(element) = node.child_or_token_at_range(range)
            && element.kind() == kind
            && element.text_range() == range
        {
            return Some(element);
        }
    }
    node.children_with_tokens()
        .nth(index)
        .filter(|element| element.kind() == kind)
}

fn child_node_at<N: AstNode>(
    node: &SyntaxNode,
    index: usize,
    kind: SyntaxKind,
    start: TextSize,
    len: TextSize,
) -> Option<N> {
    child_element_at(node, index, kind, start, len)
        .and_then(rowan::NodeOrToken::into_node)
        .and_then(N::cast)
}

fn child_token_at(
    node: &SyntaxNode,
    index: usize,
    kind: SyntaxKind,
    start: TextSize,
    len: TextSize,
) -> Option<SyntaxToken> {
    child_element_at(node, index, kind, start, len).and_then(rowan::NodeOrToken::into_token)
}

fn child_between<N: AstNode>(
    node: &SyntaxNode,
    from: impl Fn(SyntaxKind) -> bool,
    until: impl Fn(SyntaxKind) -> bool,
) -> Option<N> {
    let green = node.green();
    let mut offset = node.text_range().start();
    let mut open = false;
    for (index, element) in green.children().enumerate() {
        let kind = SyntaxKind::from_raw(element.kind().0);
        let len = element.text_len();
        match element {
            rowan::NodeOrToken::Token(_) => {
                if !open && from(kind) {
                    open = true;
                } else if open && until(kind) {
                    return None;
                }
            }
            rowan::NodeOrToken::Node(_) => {
                if open && N::can_cast(kind) {
                    return child_node_at(node, index, kind, offset, len);
                }
            }
        }
        offset += len;
    }
    None
}

fn child_before<N: AstNode>(node: &SyntaxNode, until: impl Fn(SyntaxKind) -> bool) -> Option<N> {
    let green = node.green();
    let mut offset = node.text_range().start();
    for (index, element) in green.children().enumerate() {
        let kind = SyntaxKind::from_raw(element.kind().0);
        let len = element.text_len();
        match element {
            rowan::NodeOrToken::Token(_) if until(kind) => return None,
            rowan::NodeOrToken::Token(_) => {}
            rowan::NodeOrToken::Node(_) => {
                if N::can_cast(kind) {
                    return child_node_at(node, index, kind, offset, len);
                }
            }
        }
        offset += len;
    }
    None
}

fn child_after<N: AstNode>(node: &SyntaxNode, from: impl Fn(SyntaxKind) -> bool) -> Option<N> {
    child_between(node, from, |_| false)
}

fn is_operator(kind: SyntaxKind) -> bool {
    kind.is_punct() || kind == INSTANCEOF_KW
}

pub fn has_modifier(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    if !(kind.is_reserved_keyword() || kind.is_contextual_keyword()) {
        return false;
    }
    let green = node.green();
    green.children().any(|c| {
        c.as_node().is_some_and(|n| {
            SyntaxKind::from_raw(n.kind().0) == MODIFIERS
                && n.children().any(|t| t.kind().0 == kind as u16)
        })
    })
}

fn first_token_of(node: &SyntaxNode, pred: impl Fn(SyntaxKind) -> bool) -> Option<SyntaxToken> {
    node.first_child_or_token_by_kind(&pred)?.into_token()
}

fn has_child_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    node.green()
        .children()
        .any(|child| child.kind().0 == kind as u16)
}

fn has_child_node(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    node.green()
        .children()
        .any(|child| matches!(child, rowan::NodeOrToken::Node(_)) && child.kind().0 == kind as u16)
}

fn first_token_kind_of(node: &SyntaxNode, pred: impl Fn(SyntaxKind) -> bool) -> Option<SyntaxKind> {
    for child in node.green().children() {
        let kind = SyntaxKind::from_raw(child.kind().0);
        if pred(kind) {
            return child.into_token().map(|_| kind);
        }
    }
    None
}

fn first_green_token_kind(node: &rowan::GreenNodeData) -> Option<SyntaxKind> {
    match node.children().next()? {
        rowan::NodeOrToken::Token(token) => Some(SyntaxKind::from_raw(token.kind().0)),
        rowan::NodeOrToken::Node(node) => first_green_token_kind(node),
    }
}

fn first_token_kind(node: &SyntaxNode) -> Option<SyntaxKind> {
    let green = node.green();
    first_green_token_kind(&green)
}

fn dims_count(node: &SyntaxNode) -> usize {
    let green = node.green();
    for child in green.children() {
        if let rowan::NodeOrToken::Node(node) = child
            && node.kind().0 == DIMS as u16
        {
            return node
                .children()
                .filter(|child| child.kind().0 == L_BRACK as u16)
                .count();
        }
    }
    0
}

fn name_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    first_token_of(node, |k| matches!(k, IDENT | UNDERSCORE))
}

pub fn token_name(token: &SyntaxToken) -> Cow<'_, str> {
    literals::identifier_text(token.text())
}

macro_rules! ast_node {
    ($name:ident, $kind:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name {
            syntax: SyntaxNode,
        }

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                kind == $kind
            }

            fn cast(node: SyntaxNode) -> Option<Self> {
                if Self::can_cast(node.kind()) {
                    Some($name { syntax: node })
                } else {
                    None
                }
            }

            fn syntax(&self) -> &SyntaxNode {
                &self.syntax
            }
        }
    };
}

macro_rules! ast_enum {
    ($name:ident { $($variant:ident),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant($variant),)*
        }

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                $($variant::can_cast(kind))||*
            }

            fn cast(node: SyntaxNode) -> Option<Self> {
                let kind = node.kind();
                $(if $variant::can_cast(kind) {
                    return $variant::cast(node).map($name::$variant);
                })*
                None
            }

            fn syntax(&self) -> &SyntaxNode {
                match self {
                    $($name::$variant(n) => n.syntax(),)*
                }
            }
        }
    };
}

ast_node!(CompilationUnit, COMPILATION_UNIT);
ast_node!(PackageDecl, PACKAGE_DECL);
ast_node!(ImportDecl, IMPORT_DECL);
ast_node!(ModuleDecl, MODULE_DECL);
ast_node!(ModuleBody, MODULE_BODY);
ast_node!(RequiresDirective, REQUIRES_DIRECTIVE);
ast_node!(ExportsDirective, EXPORTS_DIRECTIVE);
ast_node!(OpensDirective, OPENS_DIRECTIVE);
ast_node!(UsesDirective, USES_DIRECTIVE);
ast_node!(ProvidesDirective, PROVIDES_DIRECTIVE);
ast_node!(Name, NAME);
ast_node!(Modifiers, MODIFIERS);
ast_node!(Annotation, ANNOTATION);
ast_node!(AnnotationArgs, ANNOTATION_ARGS);
ast_node!(AnnotationPair, ANNOTATION_PAIR);
ast_node!(ElementValueArray, ELEMENT_VALUE_ARRAY);
ast_node!(ClassDecl, CLASS_DECL);
ast_node!(InterfaceDecl, INTERFACE_DECL);
ast_node!(EnumDecl, ENUM_DECL);
ast_node!(RecordDecl, RECORD_DECL);
ast_node!(AnnotationTypeDecl, ANNOTATION_TYPE_DECL);
ast_node!(TypeParameters, TYPE_PARAMETERS);
ast_node!(TypeParameter, TYPE_PARAMETER);
ast_node!(TypeBound, TYPE_BOUND);
ast_node!(ExtendsClause, EXTENDS_CLAUSE);
ast_node!(ImplementsClause, IMPLEMENTS_CLAUSE);
ast_node!(PermitsClause, PERMITS_CLAUSE);
ast_node!(ClassBody, CLASS_BODY);
ast_node!(EnumBody, ENUM_BODY);
ast_node!(EnumConstant, ENUM_CONSTANT);
ast_node!(RecordHeader, RECORD_HEADER);
ast_node!(RecordComponent, RECORD_COMPONENT);
ast_node!(FieldDecl, FIELD_DECL);
ast_node!(VariableDeclarator, VARIABLE_DECLARATOR);
ast_node!(Dims, DIMS);
ast_node!(MethodDecl, METHOD_DECL);
ast_node!(ConstructorDecl, CONSTRUCTOR_DECL);
ast_node!(CompactConstructorDecl, COMPACT_CONSTRUCTOR_DECL);
ast_node!(Initializer, INITIALIZER);
ast_node!(EmptyDecl, EMPTY_DECL);
ast_node!(ParameterList, PARAMETER_LIST);
ast_node!(Parameter, PARAMETER);
ast_node!(ReceiverParameter, RECEIVER_PARAMETER);
ast_node!(ThrowsClause, THROWS_CLAUSE);
ast_node!(DefaultValue, DEFAULT_VALUE);
ast_node!(PrimitiveType, PRIMITIVE_TYPE);
ast_node!(VoidType, VOID_TYPE);
ast_node!(ClassType, CLASS_TYPE);
ast_node!(ArrayType, ARRAY_TYPE);
ast_node!(TypeArguments, TYPE_ARGUMENTS);
ast_node!(WildcardType, WILDCARD_TYPE);
ast_node!(IntersectionType, INTERSECTION_TYPE);
ast_node!(UnionType, UNION_TYPE);
ast_node!(Block, BLOCK);
ast_node!(LocalVarDecl, LOCAL_VAR_DECL);
ast_node!(ExprStmt, EXPR_STMT);
ast_node!(IfStmt, IF_STMT);
ast_node!(WhileStmt, WHILE_STMT);
ast_node!(DoStmt, DO_STMT);
ast_node!(ForStmt, FOR_STMT);
ast_node!(ForInit, FOR_INIT);
ast_node!(ForUpdate, FOR_UPDATE);
ast_node!(ForeachStmt, FOREACH_STMT);
ast_node!(TryStmt, TRY_STMT);
ast_node!(ResourceSpec, RESOURCE_SPEC);
ast_node!(Resource, RESOURCE);
ast_node!(CatchClause, CATCH_CLAUSE);
ast_node!(CatchParameter, CATCH_PARAMETER);
ast_node!(FinallyClause, FINALLY_CLAUSE);
ast_node!(SwitchStmt, SWITCH_STMT);
ast_node!(SwitchBlock, SWITCH_BLOCK);
ast_node!(SwitchGroup, SWITCH_GROUP);
ast_node!(SwitchRule, SWITCH_RULE);
ast_node!(SwitchLabel, SWITCH_LABEL);
ast_node!(DefaultLabel, DEFAULT_LABEL);
ast_node!(CaseConstant, CASE_CONSTANT);
ast_node!(CasePattern, CASE_PATTERN);
ast_node!(Guard, GUARD);
ast_node!(SynchronizedStmt, SYNCHRONIZED_STMT);
ast_node!(ReturnStmt, RETURN_STMT);
ast_node!(ThrowStmt, THROW_STMT);
ast_node!(BreakStmt, BREAK_STMT);
ast_node!(ContinueStmt, CONTINUE_STMT);
ast_node!(YieldStmt, YIELD_STMT);
ast_node!(AssertStmt, ASSERT_STMT);
ast_node!(EmptyStmt, EMPTY_STMT);
ast_node!(LabeledStmt, LABELED_STMT);
ast_node!(Literal, LITERAL);
ast_node!(NameExpr, NAME_EXPR);
ast_node!(FieldAccess, FIELD_ACCESS);
ast_node!(ThisExpr, THIS_EXPR);
ast_node!(SuperExpr, SUPER_EXPR);
ast_node!(MethodCall, METHOD_CALL);
ast_node!(ArgList, ARG_LIST);
ast_node!(NewExpr, NEW_EXPR);
ast_node!(ArrayCreationExpr, ARRAY_CREATION_EXPR);
ast_node!(DimExpr, DIM_EXPR);
ast_node!(ArrayInitializer, ARRAY_INITIALIZER);
ast_node!(ArrayAccess, ARRAY_ACCESS);
ast_node!(CastExpr, CAST_EXPR);
ast_node!(ParenExpr, PAREN_EXPR);
ast_node!(LambdaExpr, LAMBDA_EXPR);
ast_node!(LambdaParameters, LAMBDA_PARAMETERS);
ast_node!(MethodRef, METHOD_REF);
ast_node!(ClassLiteral, CLASS_LITERAL);
ast_node!(PrefixExpr, PREFIX_EXPR);
ast_node!(PostfixExpr, POSTFIX_EXPR);
ast_node!(BinaryExpr, BINARY_EXPR);
ast_node!(InstanceofExpr, INSTANCEOF_EXPR);
ast_node!(ConditionalExpr, CONDITIONAL_EXPR);
ast_node!(AssignExpr, ASSIGN_EXPR);
ast_node!(SwitchExpr, SWITCH_EXPR);
ast_node!(StringTemplate, STRING_TEMPLATE);
ast_node!(TypePattern, TYPE_PATTERN);
ast_node!(RecordPattern, RECORD_PATTERN);
ast_node!(PatternList, PATTERN_LIST);
ast_node!(MatchAllPattern, MATCH_ALL_PATTERN);
ast_node!(ErrorNode, ERROR);

ast_enum!(TypeDecl {
    ClassDecl,
    InterfaceDecl,
    EnumDecl,
    RecordDecl,
    AnnotationTypeDecl,
});

ast_enum!(Member {
    ClassDecl,
    InterfaceDecl,
    EnumDecl,
    RecordDecl,
    AnnotationTypeDecl,
    FieldDecl,
    MethodDecl,
    ConstructorDecl,
    CompactConstructorDecl,
    Initializer,
    EmptyDecl,
});

ast_enum!(Type {
    PrimitiveType,
    VoidType,
    ClassType,
    ArrayType,
    WildcardType,
    IntersectionType,
    UnionType,
});

ast_enum!(Stmt {
    Block,
    LocalVarDecl,
    ClassDecl,
    InterfaceDecl,
    EnumDecl,
    RecordDecl,
    AnnotationTypeDecl,
    ExprStmt,
    IfStmt,
    WhileStmt,
    DoStmt,
    ForStmt,
    ForeachStmt,
    TryStmt,
    SwitchStmt,
    SynchronizedStmt,
    ReturnStmt,
    ThrowStmt,
    BreakStmt,
    ContinueStmt,
    YieldStmt,
    AssertStmt,
    EmptyStmt,
    LabeledStmt,
});

ast_enum!(Expr {
    Literal,
    NameExpr,
    FieldAccess,
    ThisExpr,
    SuperExpr,
    MethodCall,
    NewExpr,
    ArrayCreationExpr,
    ArrayInitializer,
    ArrayAccess,
    CastExpr,
    ParenExpr,
    LambdaExpr,
    MethodRef,
    ClassLiteral,
    PrefixExpr,
    PostfixExpr,
    BinaryExpr,
    InstanceofExpr,
    ConditionalExpr,
    AssignExpr,
    SwitchExpr,
    StringTemplate,
    ClassType,
    ArrayType,
    PrimitiveType,
    VoidType,
});

ast_enum!(Pattern {
    TypePattern,
    RecordPattern,
    MatchAllPattern,
});

ast_enum!(SwitchCase {
    SwitchGroup,
    SwitchRule,
});

ast_enum!(CaseLabel {
    CaseConstant,
    CasePattern,
    DefaultLabel,
});

ast_enum!(ModuleDirective {
    RequiresDirective,
    ExportsDirective,
    OpensDirective,
    UsesDirective,
    ProvidesDirective,
});

impl CompilationUnit {
    pub fn cast_root(node: SyntaxNode) -> CompilationUnit {
        CompilationUnit { syntax: node }
    }

    pub fn package(&self) -> Option<PackageDecl> {
        child(&self.syntax)
    }

    pub fn imports(&self) -> AstChildren<ImportDecl> {
        children(&self.syntax)
    }

    pub fn module(&self) -> Option<ModuleDecl> {
        child(&self.syntax)
    }

    pub fn type_decls(&self) -> AstChildren<TypeDecl> {
        children(&self.syntax)
    }

    pub fn members(&self) -> AstChildren<Member> {
        children(&self.syntax)
    }

    pub fn is_implicitly_declared_class(&self) -> bool {
        self.syntax.green().children().any(|c| {
            c.as_node().is_some_and(|n| {
                matches!(
                    SyntaxKind::from_raw(n.kind().0),
                    SyntaxKind::FIELD_DECL | SyntaxKind::METHOD_DECL | SyntaxKind::CONSTRUCTOR_DECL
                )
            })
        })
    }
}

impl PackageDecl {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }
}

impl ImportDecl {
    pub fn is_static(&self) -> bool {
        has_child_token(&self.syntax, STATIC_KW)
    }

    pub fn is_module(&self) -> bool {
        has_child_token(&self.syntax, MODULE_KW)
    }

    pub fn is_on_demand(&self) -> bool {
        has_child_token(&self.syntax, STAR)
    }

    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }
}

impl ModuleDecl {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn is_open(&self) -> bool {
        has_child_token(&self.syntax, OPEN_KW)
    }

    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }

    pub fn directives(&self) -> Vec<ModuleDirective> {
        child::<ModuleBody>(&self.syntax)
            .map(|b| children(&b.syntax).collect())
            .unwrap_or_default()
    }
}

impl RequiresDirective {
    pub fn is_transitive(&self) -> bool {
        has_child_token(&self.syntax, TRANSITIVE_KW)
    }

    pub fn is_static(&self) -> bool {
        has_child_token(&self.syntax, STATIC_KW)
    }

    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }
}

impl ExportsDirective {
    pub fn names(&self) -> AstChildren<Name> {
        children(&self.syntax)
    }
}

impl OpensDirective {
    pub fn names(&self) -> AstChildren<Name> {
        children(&self.syntax)
    }
}

impl UsesDirective {
    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }
}

impl ProvidesDirective {
    pub fn names(&self) -> AstChildren<Name> {
        children(&self.syntax)
    }
}

impl Name {
    pub fn segments(&self) -> impl Iterator<Item = SyntaxToken> + '_ {
        let mut children = self.syntax.children_with_tokens();
        std::iter::from_fn(move || {
            children.by_ref().find_map(|element| {
                let token = element.into_token()?;
                matches!(token.kind(), IDENT | UNDERSCORE).then_some(token)
            })
        })
    }

    pub fn text(&self) -> String {
        let mut out = String::with_capacity(usize::from(self.syntax.text_range().len()));
        let mut first = true;
        for child in self.syntax.green().children() {
            if let rowan::NodeOrToken::Token(token) = child {
                let kind = SyntaxKind::from_raw(token.kind().0);
                if matches!(kind, IDENT | UNDERSCORE) {
                    if !first {
                        out.push('.');
                    }
                    first = false;
                    out.push_str(&literals::identifier_text(token.text()));
                }
            }
        }
        out
    }
}

impl Modifiers {
    pub fn annotations(&self) -> AstChildren<Annotation> {
        children(&self.syntax)
    }

    pub fn keywords(&self) -> impl Iterator<Item = SyntaxToken> + '_ {
        let mut children = self.syntax.children_with_tokens();
        std::iter::from_fn(move || {
            children.by_ref().find_map(|element| {
                let token = element.into_token()?;
                (token.kind().is_reserved_keyword() || token.kind().is_contextual_keyword())
                    .then_some(token)
            })
        })
    }

    pub fn has(&self, kind: SyntaxKind) -> bool {
        (kind.is_reserved_keyword() || kind.is_contextual_keyword())
            && has_child_token(&self.syntax, kind)
    }
}

impl Annotation {
    pub fn name(&self) -> Option<Name> {
        child(&self.syntax)
    }

    pub fn args(&self) -> Option<AnnotationArgs> {
        child(&self.syntax)
    }
}

impl AnnotationPair {
    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

macro_rules! type_decl_common {
    ($name:ident) => {
        impl $name {
            pub fn modifiers(&self) -> Option<Modifiers> {
                child(&self.syntax)
            }

            pub fn name(&self) -> Option<SyntaxToken> {
                name_token(&self.syntax)
            }

            pub fn type_parameters(&self) -> Option<TypeParameters> {
                child(&self.syntax)
            }

            pub fn extends_clause(&self) -> Option<ExtendsClause> {
                child(&self.syntax)
            }

            pub fn implements_clause(&self) -> Option<ImplementsClause> {
                child(&self.syntax)
            }

            pub fn permits_clause(&self) -> Option<PermitsClause> {
                child(&self.syntax)
            }

            pub fn doc_comment(&self) -> Option<SyntaxToken> {
                doc_comment(&self.syntax)
            }
        }
    };
}

type_decl_common!(ClassDecl);
type_decl_common!(InterfaceDecl);
type_decl_common!(EnumDecl);
type_decl_common!(RecordDecl);
type_decl_common!(AnnotationTypeDecl);

fn doc_comment(node: &SyntaxNode) -> Option<SyntaxToken> {
    let green = node.green();
    let mut offset = node.text_range().start();
    let mut found = None;
    for (index, element) in green.children().enumerate() {
        let kind = SyntaxKind::from_raw(element.kind().0);
        let len = element.text_len();
        match element {
            rowan::NodeOrToken::Token(_) => {
                if !kind.is_trivia() {
                    break;
                }
                if kind.is_doc_comment() {
                    found = Some((index, kind, offset, len));
                }
            }
            rowan::NodeOrToken::Node(_) => break,
        }
        offset += len;
    }
    let (index, kind, start, len) = found?;
    child_token_at(node, index, kind, start, len)
}

impl ClassDecl {
    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl InterfaceDecl {
    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl AnnotationTypeDecl {
    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl RecordDecl {
    pub fn header(&self) -> Option<RecordHeader> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl EnumDecl {
    pub fn body(&self) -> Option<EnumBody> {
        child(&self.syntax)
    }
}

impl ClassBody {
    pub fn members(&self) -> AstChildren<Member> {
        children(&self.syntax)
    }
}

impl EnumBody {
    pub fn constants(&self) -> AstChildren<EnumConstant> {
        children(&self.syntax)
    }

    pub fn members(&self) -> AstChildren<Member> {
        children(&self.syntax)
    }
}

impl EnumConstant {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn args(&self) -> Option<ArgList> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl RecordHeader {
    pub fn components(&self) -> AstChildren<RecordComponent> {
        children(&self.syntax)
    }
}

impl RecordComponent {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn is_varargs(&self) -> bool {
        has_child_token(&self.syntax, ELLIPSIS)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl TypeParameters {
    pub fn params(&self) -> AstChildren<TypeParameter> {
        children(&self.syntax)
    }
}

impl TypeParameter {
    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn annotations(&self) -> AstChildren<Annotation> {
        children(&self.syntax)
    }

    pub fn bounds(&self) -> Vec<Type> {
        child::<TypeBound>(&self.syntax)
            .map(|b| children(&b.syntax).collect())
            .unwrap_or_default()
    }
}

impl ExtendsClause {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl ImplementsClause {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl PermitsClause {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl FieldDecl {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn declarators(&self) -> AstChildren<VariableDeclarator> {
        children(&self.syntax)
    }

    pub fn doc_comment(&self) -> Option<SyntaxToken> {
        doc_comment(&self.syntax)
    }
}

impl LocalVarDecl {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn declarators(&self) -> AstChildren<VariableDeclarator> {
        children(&self.syntax)
    }
}

impl VariableDeclarator {
    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn dims(&self) -> usize {
        dims_count(&self.syntax)
    }

    pub fn initializer(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl Dims {
    pub fn count(&self) -> usize {
        self.syntax
            .green()
            .children()
            .filter(|child| child.kind().0 == L_BRACK as u16)
            .count()
    }
}

macro_rules! callable_common {
    ($name:ident) => {
        impl $name {
            pub fn modifiers(&self) -> Option<Modifiers> {
                child(&self.syntax)
            }

            pub fn type_parameters(&self) -> Option<TypeParameters> {
                child(&self.syntax)
            }

            pub fn name(&self) -> Option<SyntaxToken> {
                name_token(&self.syntax)
            }

            pub fn parameters(&self) -> Option<ParameterList> {
                child(&self.syntax)
            }

            pub fn throws_clause(&self) -> Option<ThrowsClause> {
                child(&self.syntax)
            }

            pub fn body(&self) -> Option<Block> {
                child(&self.syntax)
            }

            pub fn doc_comment(&self) -> Option<SyntaxToken> {
                doc_comment(&self.syntax)
            }
        }
    };
}

callable_common!(MethodDecl);
callable_common!(ConstructorDecl);
callable_common!(CompactConstructorDecl);

impl MethodDecl {
    pub fn return_type(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn default_value(&self) -> Option<DefaultValue> {
        child(&self.syntax)
    }

    pub fn extra_dims(&self) -> usize {
        dims_count(&self.syntax)
    }
}

impl Initializer {
    pub fn is_static(&self) -> bool {
        has_modifier(&self.syntax, STATIC_KW)
    }

    pub fn body(&self) -> Option<Block> {
        child(&self.syntax)
    }
}

impl ParameterList {
    pub fn receiver(&self) -> Option<ReceiverParameter> {
        child(&self.syntax)
    }

    pub fn params(&self) -> AstChildren<Parameter> {
        children(&self.syntax)
    }
}

impl Parameter {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn is_varargs(&self) -> bool {
        has_child_token(&self.syntax, ELLIPSIS)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn dims(&self) -> usize {
        dims_count(&self.syntax)
    }
}

impl ThrowsClause {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl PrimitiveType {
    pub fn kind(&self) -> Option<SyntaxKind> {
        first_token_kind_of(&self.syntax, SyntaxKind::is_primitive_type)
    }
}

impl ClassType {
    pub fn qualifier(&self) -> Option<ClassType> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn type_arguments(&self) -> Option<TypeArguments> {
        child(&self.syntax)
    }

    pub fn annotations(&self) -> AstChildren<Annotation> {
        children(&self.syntax)
    }

    pub fn qualified_name(&self) -> String {
        let mut out = String::new();
        if let Some(q) = self.qualifier() {
            out.push_str(&q.qualified_name());
            out.push('.');
        } else if let Some(n) = child::<NameExpr>(&self.syntax) {
            if let Some(t) = n.name() {
                out.push_str(&token_name(&t));
            }
            return out;
        }
        if let Some(t) = self.name() {
            out.push_str(&token_name(&t));
        }
        out
    }
}

impl ArrayType {
    pub fn element(&self) -> Option<Type> {
        child(&self.syntax)
    }
}

impl TypeArguments {
    pub fn args(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }

    pub fn is_diamond(&self) -> bool {
        !self
            .syntax
            .green()
            .children()
            .any(|child| child.as_node().is_some())
    }
}

impl WildcardType {
    pub fn bound_kind(&self) -> Option<SyntaxKind> {
        first_token_kind_of(&self.syntax, |k| matches!(k, EXTENDS_KW | SUPER_KW))
    }

    pub fn bound(&self) -> Option<Type> {
        child(&self.syntax)
    }
}

impl IntersectionType {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl UnionType {
    pub fn types(&self) -> AstChildren<Type> {
        children(&self.syntax)
    }
}

impl Block {
    pub fn statements(&self) -> AstChildren<Stmt> {
        children(&self.syntax)
    }
}

impl ExprStmt {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

fn stmts(node: &SyntaxNode) -> AstChildren<Stmt> {
    children(node)
}

impl IfStmt {
    pub fn condition(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }

    pub fn then_branch(&self) -> Option<Stmt> {
        child_before(&self.syntax, |k| k == ELSE_KW)
    }

    pub fn else_branch(&self) -> Option<Stmt> {
        child_after(&self.syntax, |k| k == ELSE_KW)
    }
}

impl WhileStmt {
    pub fn condition(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }

    pub fn body(&self) -> Option<Stmt> {
        stmts(&self.syntax).next()
    }
}

impl DoStmt {
    pub fn body(&self) -> Option<Stmt> {
        child_before(&self.syntax, |k| k == WHILE_KW)
    }

    pub fn condition(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }
}

impl ForStmt {
    pub fn init(&self) -> Option<ForInit> {
        child(&self.syntax)
    }

    pub fn condition(&self) -> Option<Expr> {
        let green = self.syntax.green();
        let mut offset = self.syntax.text_range().start();
        let mut semicolons = 0;
        for (index, element) in green.children().enumerate() {
            let kind = SyntaxKind::from_raw(element.kind().0);
            let len = element.text_len();
            match element {
                rowan::NodeOrToken::Token(_) if kind == SEMICOLON => {
                    semicolons += 1;
                    if semicolons == 2 {
                        return None;
                    }
                }
                rowan::NodeOrToken::Node(_) if semicolons == 1 => {
                    if Expr::can_cast(kind)
                        && let Some(expr) = child_node_at(&self.syntax, index, kind, offset, len)
                    {
                        return Some(expr);
                    }
                }
                _ => {}
            }
            offset += len;
        }
        None
    }

    pub fn update(&self) -> Option<ForUpdate> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<Stmt> {
        child_after(&self.syntax, |k| k == R_PAREN)
    }
}

impl ForInit {
    pub fn local_var_decl(&self) -> Option<LocalVarDecl> {
        child(&self.syntax)
    }

    pub fn expressions(&self) -> AstChildren<ExprStmt> {
        children(&self.syntax)
    }
}

impl ForUpdate {
    pub fn expressions(&self) -> AstChildren<ExprStmt> {
        children(&self.syntax)
    }
}

impl ForeachStmt {
    pub fn variable(&self) -> Option<LocalVarDecl> {
        child_before(&self.syntax, |k| k == COLON)
    }

    pub fn iterable(&self) -> Option<Expr> {
        child_between(&self.syntax, |k| k == COLON, |k| k == R_PAREN)
    }

    pub fn body(&self) -> Option<Stmt> {
        child_after(&self.syntax, |k| k == R_PAREN)
    }
}

impl TryStmt {
    pub fn resources(&self) -> Option<ResourceSpec> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<Block> {
        child(&self.syntax)
    }

    pub fn catches(&self) -> AstChildren<CatchClause> {
        children(&self.syntax)
    }

    pub fn finally(&self) -> Option<FinallyClause> {
        child(&self.syntax)
    }
}

impl ResourceSpec {
    pub fn resources(&self) -> AstChildren<Resource> {
        children(&self.syntax)
    }
}

impl CatchClause {
    pub fn parameter(&self) -> Option<CatchParameter> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<Block> {
        child(&self.syntax)
    }
}

impl Resource {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn declarator(&self) -> Option<VariableDeclarator> {
        child(&self.syntax)
    }

    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl CatchParameter {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn types(&self) -> Vec<Type> {
        match child::<Type>(&self.syntax) {
            Some(Type::UnionType(u)) => u.types().collect(),
            Some(t) => vec![t],
            None => Vec::new(),
        }
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl FinallyClause {
    pub fn body(&self) -> Option<Block> {
        child(&self.syntax)
    }
}

impl SwitchStmt {
    pub fn selector(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }

    pub fn block(&self) -> Option<SwitchBlock> {
        child(&self.syntax)
    }
}

impl SwitchExpr {
    pub fn selector(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }

    pub fn block(&self) -> Option<SwitchBlock> {
        child(&self.syntax)
    }
}

impl SwitchBlock {
    pub fn cases(&self) -> AstChildren<SwitchCase> {
        children(&self.syntax)
    }
}

impl SwitchGroup {
    pub fn label(&self) -> Option<SwitchLabel> {
        child(&self.syntax)
    }

    pub fn statements(&self) -> AstChildren<Stmt> {
        children(&self.syntax)
    }
}

impl SwitchRule {
    pub fn label(&self) -> Option<SwitchLabel> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<Stmt> {
        child(&self.syntax)
    }
}

impl SwitchLabel {
    pub fn is_default(&self) -> bool {
        has_child_token(&self.syntax, DEFAULT_KW)
    }

    pub fn labels(&self) -> AstChildren<CaseLabel> {
        children(&self.syntax)
    }

    pub fn guard(&self) -> Option<Guard> {
        child(&self.syntax)
    }
}

impl CaseConstant {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl CasePattern {
    pub fn pattern(&self) -> Option<Pattern> {
        child(&self.syntax)
    }
}

impl Guard {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl ReturnStmt {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl ThrowStmt {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl YieldStmt {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl BreakStmt {
    pub fn label(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl ContinueStmt {
    pub fn label(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl LabeledStmt {
    pub fn label(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }

    pub fn body(&self) -> Option<Stmt> {
        child(&self.syntax)
    }
}

impl SynchronizedStmt {
    pub fn lock(&self) -> Option<Expr> {
        child::<ParenExpr>(&self.syntax).and_then(|p| p.expr())
    }

    pub fn body(&self) -> Option<Block> {
        child(&self.syntax)
    }
}

impl AssertStmt {
    pub fn condition(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == COLON)
    }

    pub fn detail(&self) -> Option<Expr> {
        child_after(&self.syntax, |k| k == COLON)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiteralValue {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Char(u16),
    String(Vec<u16>),
    Boolean(bool),
    Null,
    Invalid,
}

impl Literal {
    pub fn token(&self) -> Option<SyntaxToken> {
        self.syntax.first_token()
    }

    pub fn kind(&self) -> Option<SyntaxKind> {
        first_token_kind(&self.syntax)
    }

    pub fn is_negated(&self) -> bool {
        self.syntax
            .parent()
            .is_some_and(|p| p.kind() == PREFIX_EXPR && has_child_token(&p, MINUS))
    }

    pub fn value(&self) -> LiteralValue {
        let Some(tok) = self.token() else {
            return LiteralValue::Invalid;
        };
        let text = tok.text();
        let negated = self.is_negated();
        match tok.kind() {
            INT_LITERAL => literals::int_literal_value(text, negated)
                .map_or(LiteralValue::Invalid, LiteralValue::Int),
            LONG_LITERAL => literals::long_literal_value(text, negated)
                .map_or(LiteralValue::Invalid, LiteralValue::Long),
            FLOAT_LITERAL => literals::float_literal_value(text)
                .map_or(LiteralValue::Invalid, LiteralValue::Float),
            DOUBLE_LITERAL => literals::double_literal_value(text)
                .map_or(LiteralValue::Invalid, LiteralValue::Double),
            CHAR_LITERAL => {
                literals::char_literal_value(text).map_or(LiteralValue::Invalid, LiteralValue::Char)
            }
            STRING_LITERAL => LiteralValue::String(literals::string_literal_value(text)),
            TEXT_BLOCK => LiteralValue::String(literals::text_block_value(text)),
            TRUE_KW => LiteralValue::Boolean(true),
            FALSE_KW => LiteralValue::Boolean(false),
            NULL_KW => LiteralValue::Null,
            _ => LiteralValue::Invalid,
        }
    }
}

impl NameExpr {
    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl FieldAccess {
    pub fn receiver(&self) -> Option<Expr> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl StringTemplate {
    pub fn processor(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == DOT).filter(|_| has_child_token(&self.syntax, DOT))
    }

    pub fn fragment_tokens(&self) -> Vec<SyntaxToken> {
        self.syntax
            .children_with_tokens()
            .by_kind(|kind| {
                matches!(
                    kind,
                    STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN | TEMPLATE_MID | TEMPLATE_END
                )
            })
            .filter_map(|e| e.into_token())
            .collect()
    }

    pub fn embedded(&self) -> Vec<Option<Expr>> {
        let green = self.syntax.green();
        let mut offset = self.syntax.text_range().start();
        let mut out: Vec<Option<Expr>> = Vec::new();
        let mut open = false;
        for (index, element) in green.children().enumerate() {
            let kind = SyntaxKind::from_raw(element.kind().0);
            let len = element.text_len();
            match element {
                rowan::NodeOrToken::Token(_) => match kind {
                    TEMPLATE_BEGIN | TEMPLATE_MID => {
                        out.push(None);
                        open = true;
                    }
                    TEMPLATE_END => open = false,
                    _ => {}
                },
                rowan::NodeOrToken::Node(_) => {
                    if open
                        && Expr::can_cast(kind)
                        && let Some(slot) = out.last_mut()
                        && slot.is_none()
                    {
                        *slot = child_node_at(&self.syntax, index, kind, offset, len);
                    }
                }
            }
            offset += len;
        }
        out
    }

    pub fn fragments(&self) -> Vec<Vec<u16>> {
        let green = self.syntax.green();
        let mut texts: Vec<&str> = Vec::new();
        for element in green.children() {
            if let rowan::NodeOrToken::Token(token) = element {
                let kind = SyntaxKind::from_raw(token.kind().0);
                if matches!(
                    kind,
                    STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN | TEMPLATE_MID | TEMPLATE_END
                ) {
                    texts.push(token.text());
                }
            }
        }
        literals::template_fragments(&texts)
    }
}

impl ThisExpr {
    pub fn qualifier(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl SuperExpr {
    pub fn qualifier(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl MethodCall {
    pub fn receiver(&self) -> Option<Expr> {
        child(&self.syntax)
    }

    pub fn type_arguments(&self) -> Option<TypeArguments> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        first_token_of(&self.syntax, |k| {
            matches!(k, IDENT | UNDERSCORE | THIS_KW | SUPER_KW)
        })
    }

    pub fn args(&self) -> Option<ArgList> {
        child(&self.syntax)
    }

    pub fn is_constructor_invocation(&self) -> bool {
        first_token_kind_of(&self.syntax, |k| {
            matches!(k, IDENT | UNDERSCORE | THIS_KW | SUPER_KW)
        })
        .is_some_and(|kind| matches!(kind, THIS_KW | SUPER_KW))
    }
}

impl ArgList {
    pub fn args(&self) -> AstChildren<Expr> {
        children(&self.syntax)
    }
}

impl NewExpr {
    pub fn outer(&self) -> Option<Expr> {
        let green = self.syntax.green();
        let mut offset = self.syntax.text_range().start();
        for (index, element) in green.children().enumerate() {
            let kind = SyntaxKind::from_raw(element.kind().0);
            let len = element.text_len();
            match element {
                rowan::NodeOrToken::Token(_) if kind == NEW_KW => return None,
                rowan::NodeOrToken::Node(_) => {
                    if Expr::can_cast(kind) {
                        return child_node_at(&self.syntax, index, kind, offset, len);
                    }
                    return None;
                }
                _ => {}
            }
            offset += len;
        }
        None
    }

    pub fn ty(&self) -> Option<ClassType> {
        children::<ClassType>(&self.syntax).last()
    }

    pub fn args(&self) -> Option<ArgList> {
        child(&self.syntax)
    }

    pub fn body(&self) -> Option<ClassBody> {
        child(&self.syntax)
    }
}

impl ArrayCreationExpr {
    pub fn element_type(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn dim_exprs(&self) -> AstChildren<DimExpr> {
        children(&self.syntax)
    }

    pub fn extra_dims(&self) -> usize {
        dims_count(&self.syntax)
    }

    pub fn initializer(&self) -> Option<ArrayInitializer> {
        child(&self.syntax)
    }
}

impl DimExpr {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl ArrayInitializer {
    pub fn elements(&self) -> AstChildren<Expr> {
        children(&self.syntax)
    }
}

impl ArrayAccess {
    pub fn array(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == L_BRACK)
    }

    pub fn index(&self) -> Option<Expr> {
        child_between(&self.syntax, |k| k == L_BRACK, |k| k == R_BRACK)
    }
}

impl CastExpr {
    pub fn ty(&self) -> Option<Type> {
        child_between(&self.syntax, |k| k == L_PAREN, |k| k == R_PAREN)
    }

    pub fn expr(&self) -> Option<Expr> {
        child_after(&self.syntax, |k| k == R_PAREN)
    }
}

impl ParenExpr {
    pub fn expr(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl LambdaExpr {
    pub fn parameters(&self) -> Vec<Parameter> {
        self.syntax
            .first_child_by_kind(&|kind| matches!(kind, LAMBDA_PARAMETERS | PARAMETER_LIST))
            .map(|node| children(&node).collect())
            .unwrap_or_default()
    }

    pub fn has_explicit_types(&self) -> bool {
        has_child_node(&self.syntax, PARAMETER_LIST)
    }

    pub fn body_block(&self) -> Option<Block> {
        child_after(&self.syntax, |k| k == ARROW)
    }

    pub fn body_expr(&self) -> Option<Expr> {
        child_after(&self.syntax, |k| k == ARROW)
    }
}

impl MethodRef {
    pub fn qualifier(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == COLON2)
    }

    pub fn type_arguments(&self) -> Option<TypeArguments> {
        child_after(&self.syntax, |k| k == COLON2)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        let green = self.syntax.green();
        let mut offset = self.syntax.text_range().start();
        let mut after = false;
        for (index, element) in green.children().enumerate() {
            let kind = SyntaxKind::from_raw(element.kind().0);
            let len = element.text_len();
            if let rowan::NodeOrToken::Token(_) = element {
                if kind == COLON2 {
                    after = true;
                } else if after && matches!(kind, IDENT | UNDERSCORE | NEW_KW) {
                    return child_token_at(&self.syntax, index, kind, offset, len);
                }
            }
            offset += len;
        }
        None
    }

    pub fn is_constructor_ref(&self) -> bool {
        self.name().is_some_and(|t| t.kind() == NEW_KW)
    }
}

impl ClassLiteral {
    pub fn ty(&self) -> Option<Expr> {
        child(&self.syntax)
    }

    pub fn class_type(&self) -> Option<Type> {
        child(&self.syntax)
    }
}

fn operator_kind(node: &SyntaxNode) -> Option<SyntaxKind> {
    first_token_kind_of(node, is_operator)
}

impl PrefixExpr {
    pub fn op(&self) -> Option<SyntaxKind> {
        operator_kind(&self.syntax)
    }

    pub fn operand(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl PostfixExpr {
    pub fn op(&self) -> Option<SyntaxKind> {
        operator_kind(&self.syntax)
    }

    pub fn operand(&self) -> Option<Expr> {
        child(&self.syntax)
    }
}

impl BinaryExpr {
    pub fn op(&self) -> Option<SyntaxKind> {
        operator_kind(&self.syntax)
    }

    pub fn lhs(&self) -> Option<Expr> {
        child_before(&self.syntax, is_operator)
    }

    pub fn rhs(&self) -> Option<Expr> {
        child_after(&self.syntax, is_operator)
    }
}

impl AssignExpr {
    pub fn op(&self) -> Option<SyntaxKind> {
        operator_kind(&self.syntax)
    }

    pub fn lhs(&self) -> Option<Expr> {
        child_before(&self.syntax, is_operator)
    }

    pub fn rhs(&self) -> Option<Expr> {
        child_after(&self.syntax, is_operator)
    }
}

impl ConditionalExpr {
    pub fn condition(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == QUESTION)
    }

    pub fn then_expr(&self) -> Option<Expr> {
        child_between(&self.syntax, |k| k == QUESTION, |k| k == COLON)
    }

    pub fn else_expr(&self) -> Option<Expr> {
        child_after(&self.syntax, |k| k == COLON)
    }
}

impl InstanceofExpr {
    pub fn expr(&self) -> Option<Expr> {
        child_before(&self.syntax, |k| k == INSTANCEOF_KW)
    }

    pub fn ty(&self) -> Option<Type> {
        child_after(&self.syntax, |k| k == INSTANCEOF_KW)
    }

    pub fn pattern(&self) -> Option<Pattern> {
        child_after(&self.syntax, |k| k == INSTANCEOF_KW)
    }
}

impl TypePattern {
    pub fn modifiers(&self) -> Option<Modifiers> {
        child(&self.syntax)
    }

    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn name(&self) -> Option<SyntaxToken> {
        name_token(&self.syntax)
    }
}

impl RecordPattern {
    pub fn ty(&self) -> Option<Type> {
        child(&self.syntax)
    }

    pub fn components(&self) -> Vec<Pattern> {
        child::<PatternList>(&self.syntax)
            .map(|l| children(&l.syntax).collect())
            .unwrap_or_default()
    }
}
