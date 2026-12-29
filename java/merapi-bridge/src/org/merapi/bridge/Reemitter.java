package org.merapi.bridge;

import com.sun.source.tree.BlockTree;
import com.sun.source.tree.ClassTree;
import com.sun.source.tree.CompilationUnitTree;
import com.sun.source.tree.MethodTree;
import com.sun.source.tree.ModifiersTree;
import com.sun.source.tree.StatementTree;
import com.sun.source.tree.Tree;
import com.sun.source.tree.VariableTree;
import com.sun.source.util.JavacTask;
import com.sun.source.util.SourcePositions;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.source.util.TreeScanner;
import com.sun.source.util.Trees;
import com.sun.tools.javac.tree.JCTree;
import java.io.IOException;
import java.io.StringWriter;
import java.net.URI;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import javax.tools.JavaFileObject;

final class Reemitter implements TaskListener {
    private static final long GENERATEDCONSTR = 1L << 36;
    private static final long GENERATED_MEMBER = 1L << 24;
    private static final long ENUM = 1L << 14;
    private static final long RECORD = 1L << 61;

    private record Entry(long shape, long start, long end) {
    }

    private static final class Unit {
        final String path;
        final JavaFileObject file;
        final Map<Tree, Entry> entries = new IdentityHashMap<>();
        final Map<Tree, List<Tree>> members = new IdentityHashMap<>();
        final Map<Tree, Long> classStarts = new IdentityHashMap<>();
        final Map<Tree, List<long[]>> annotations = new IdentityHashMap<>();
        final Map<Tree, Long> flags = new IdentityHashMap<>();
        final Map<Tree, Long> components = new IdentityHashMap<>();
        boolean deep;
        String text;
        int[] lineStarts;

        Unit(String path, JavaFileObject file) {
            this.path = path;
            this.file = file;
        }

        void load() throws IOException {
            if (text == null) {
                text = file.getCharContent(true).toString();
                lineStarts = LinePretty.lineStarts(text);
            }
        }
    }

    static boolean implicitSuper(JCTree.JCBlock block, JCTree statement) {
        return statement.pos == block.pos
                && statement instanceof JCTree.JCExpressionStatement expression
                && expression.expr instanceof JCTree.JCMethodInvocation call
                && call.args.isEmpty()
                && call.meth instanceof JCTree.JCIdent name
                && name.name.contentEquals("super");
    }

    private static List<? extends StatementTree> written(BlockTree tree) {
        JCTree.JCBlock block = (JCTree.JCBlock) tree;
        for (JCTree.JCStatement statement : block.stats) {
            if (implicitSuper(block, statement)) {
                return block.stats.stream().filter(s -> !implicitSuper(block, s)).toList();
            }
        }
        return block.stats;
    }

    private static final class Shape extends TreeScanner<Void, Void> {
        long hash = 17;

        void reset() {
            hash = 17;
        }

        void mix(long value) {
            hash = (hash ^ value) * 0x100000001b3L;
        }

        @Override
        public Void visitBlock(BlockTree block, Void unused) {
            scan(written(block), null);
            return null;
        }

        @Override
        public Void scan(Tree tree, Void unused) {
            if (tree != null) {
                mix(System.identityHashCode(tree));
                if (tree instanceof JCTree.JCModifiers mods) {
                    mix(mods.flags);
                } else if (tree instanceof JCTree.JCIdent ident) {
                    mix(System.identityHashCode(ident.name));
                } else if (tree instanceof JCTree.JCFieldAccess select) {
                    mix(System.identityHashCode(select.name));
                } else if (tree instanceof JCTree.JCLiteral literal) {
                    mix(java.util.Objects.hashCode(literal.value));
                }
            } else {
                mix(1);
            }
            return super.scan(tree, unused);
        }
    }

    private static final class Content extends TreeScanner<Void, Void> {
        long hash = 17;

        void mix(long value) {
            hash = (hash ^ value) * 0x100000001b3L;
        }

        @Override
        public Void visitBlock(BlockTree block, Void unused) {
            scan(written(block), null);
            return null;
        }

        @Override
        public Void scan(Tree tree, Void unused) {
            if (tree == null) {
                mix(1);
                return null;
            }
            mix(tree.getKind().ordinal() + 2);
            if (tree instanceof JCTree.JCIdent ident) {
                mix(ident.name.toString().hashCode());
            } else if (tree instanceof JCTree.JCFieldAccess select) {
                mix(select.name.toString().hashCode());
            } else if (tree instanceof JCTree.JCLiteral literal) {
                mix(java.util.Objects.hashCode(literal.value));
            } else if (tree instanceof JCTree.JCPrimitiveTypeTree primitive) {
                mix(primitive.typetag.ordinal());
            } else if (tree instanceof JCTree.JCAnnotation annotation) {
                scan(annotation.annotationType, null);
                for (JCTree.JCExpression argument : annotation.args) {
                    scan(argument instanceof JCTree.JCAssign assign && assign.lhs instanceof JCTree.JCIdent name
                            && name.name.contentEquals("value") ? assign.rhs : argument, null);
                }
                return null;
            }
            super.scan(tree, null);
            mix(3);
            return null;
        }
    }

    static long content(Tree tree) {
        Content content = new Content();
        content.scan(tree, null);
        return content.hash;
    }

    private static long componentContent(Tree member) {
        JCTree.JCVariableDecl field = (JCTree.JCVariableDecl) member;
        Content content = new Content();
        content.mix(field.name.toString().hashCode());
        content.mix(LinePretty.isVarargs(field) ? 1 : 0);
        content.scan(field.vartype, null);
        for (JCTree.JCAnnotation annotation : LinePretty.componentAnnotations(field)) {
            content.scan(annotation, null);
        }
        return content.hash;
    }

    private long deepShape(Tree tree) {
        Shape shape = scanner;
        shape.reset();
        shape.scan(tree, null);
        return shape.hash;
    }

    private long shallowShape(Tree tree) {
        Shape shape = scanner;
        shape.reset();
        shape.mix(System.identityHashCode(tree));
        if (tree instanceof JCTree.JCModifiers mods) {
            shape.mix(mods.flags);
            shape.mix(System.identityHashCode(mods.annotations));
        } else if (tree instanceof JCTree.JCMethodDecl method) {
            shape.mix(method.mods.flags);
            shape.mix(System.identityHashCode(method.mods.annotations));
            shape.mix(System.identityHashCode(method.params));
            shape.mix(System.identityHashCode(method.restype));
            shape.mix(System.identityHashCode(method.thrown));
            shape.mix(System.identityHashCode(method.body));
            if (method.body != null) {
                var stats = method.body.stats;
                boolean added = stats.nonEmpty() && implicitSuper(method.body, stats.head);
                shape.mix(System.identityHashCode(added ? stats.tail : stats));
            }
        } else if (tree instanceof JCTree.JCVariableDecl variable) {
            shape.mix(variable.mods.flags);
            shape.mix(System.identityHashCode(variable.mods.annotations));
            shape.mix(System.identityHashCode(variable.vartype));
            shape.mix(System.identityHashCode(variable.init));
        } else {
            return deepShape(tree);
        }
        return shape.hash;
    }

    private long shape(Unit unit, Tree tree) {
        return unit.deep ? deepShape(tree) : shallowShape(tree);
    }

    private static boolean startsWithLombok(JCTree tree) {
        JCTree original = tree;
        boolean access = false;
        while (tree instanceof JCTree.JCFieldAccess field) {
            access = true;
            tree = field.selected;
        }
        if (tree instanceof JCTree.JCIdent ident) {
            String name = ident.name.toString();
            return name.startsWith("lombok.") || (access && name.equals("lombok"));
        }
        return original.toString().startsWith("lombok.");
    }

    private static boolean mentionsLombok(CompilationUnitTree cu) {
        for (Tree tree : cu.getImports()) {
            if (tree instanceof com.sun.source.tree.ImportTree imp
                    && startsWithLombok((JCTree) imp.getQualifiedIdentifier())) {
                return true;
            }
        }
        for (Tree type : cu.getTypeDecls()) {
            if (type instanceof ClassTree c && usesLombok(c)) {
                return true;
            }
        }
        return false;
    }

    private static boolean lombokAnnotation(ModifiersTree mods) {
        for (Tree annotation : mods.getAnnotations()) {
            if (startsWithLombok(((JCTree.JCAnnotation) annotation).annotationType)) {
                return true;
            }
        }
        return false;
    }

    private static boolean usesLombok(ClassTree c) {
        if (lombokAnnotation(c.getModifiers())) {
            return true;
        }
        for (Tree member : c.getMembers()) {
            if (member instanceof ClassTree nested) {
                if (usesLombok(nested)) {
                    return true;
                }
            } else if (member instanceof MethodTree m) {
                if (lombokAnnotation(m.getModifiers())) {
                    return true;
                }
                for (VariableTree p : m.getParameters()) {
                    if (lombokAnnotation(p.getModifiers())) {
                        return true;
                    }
                }
            } else if (member instanceof VariableTree v && lombokAnnotation(v.getModifiers())) {
                return true;
            }
        }
        return false;
    }

    private record Piece(JCTree tree, ClassTree owner, int offset, String text, int[] members) {
    }

    private record Edit(int start, int end, String text, List<Piece> pieces) {
        Edit(int start, int end, String text) {
            this(start, end, text, List.of());
        }
    }

    private static final class Members {
        final StringBuilder text = new StringBuilder();
        final List<Piece> pieces = new ArrayList<>();

        void add(Tree tree, ClassTree owner, String printed, int[] members) {
            pieces.add(new Piece((JCTree) tree, owner, text.length(), printed, members));
            text.append(printed).append(' ');
        }
    }

    private final SourcePositions positions;
    private final Map<CompilationUnitTree, Unit> units = new LinkedHashMap<>();
    private final Printer printer;
    private final Shape scanner = new Shape();
    private final JavacTask task;

    Reemitter(JavacTask task) {
        this.task = task;
        this.positions = Trees.instance(task).getSourcePositions();
        this.printer = Printer.create();
    }

    boolean available() {
        return printer != null;
    }

    @Override
    public void started(TaskEvent e) {
        if (e.getKind() == TaskEvent.Kind.ANALYZE) {
            results();
        }
    }

    private Map<String, String> snapshot;

    Map<String, String> results() {
        if (snapshot == null) {
            snapshot = reemit();
        }
        return snapshot;
    }

    @Override
    public void finished(TaskEvent e) {
        if (e.getKind() == TaskEvent.Kind.ANNOTATION_PROCESSING) {
            results();
            return;
        }
        if (e.getKind() != TaskEvent.Kind.ENTER || e.getCompilationUnit() == null) {
            return;
        }
        CompilationUnitTree cu = e.getCompilationUnit();
        if (units.containsKey(cu)) {
            return;
        }
        URI uri = cu.getSourceFile().toUri();
        if (!"file".equals(uri.getScheme())) {
            return;
        }
        Unit unit = new Unit(Path.of(uri).toString(), cu.getSourceFile());
        unit.deep = mentionsLombok(cu);
        for (Tree type : cu.getTypeDecls()) {
            if (type instanceof ClassTree c) {
                snapshot(cu, unit, c);
            }
        }
        units.put(cu, unit);
    }

    private void snapshot(CompilationUnitTree cu, Unit unit, ClassTree c) {
        ModifiersTree mods = c.getModifiers();
        unit.entries.put(c, new Entry(shape(unit, mods), positions.getStartPosition(cu, mods),
                positions.getEndPosition(cu, mods)));
        unit.classStarts.put(c, positions.getStartPosition(cu, c));
        unit.flags.put(c, ((JCTree.JCModifiers) mods).flags);
        List<long[]> ranges = null;
        for (Tree annotation : mods.getAnnotations()) {
            if (ranges == null) {
                ranges = new ArrayList<>();
            }
            ranges.add(new long[] {positions.getStartPosition(cu, annotation), positions.getEndPosition(cu, annotation)});
        }
        unit.annotations.put(c, ranges == null ? List.of() : ranges);
        List<Tree> members = new ArrayList<>(c.getMembers());
        unit.members.put(c, members);
        for (Tree member : members) {
            if (member instanceof ClassTree nested) {
                snapshot(cu, unit, nested);
                continue;
            }
            unit.entries.put(member, new Entry(shape(unit, member), positions.getStartPosition(cu, member),
                    positions.getEndPosition(cu, member)));
            if (component(member)) {
                unit.components.put(member, componentContent(member));
            }
        }
    }

    private static final long[] KEYWORD_FLAGS = {1, 4, 2, 0x400, 8, 1L << 48, 1L << 63, 0x10, 0x800};
    private static final String[] KEYWORDS = {"public", "protected", "private", "abstract", "static", "sealed",
        "non-sealed", "final", "strictfp"};

    private String header(CompilationUnitTree cu, Unit unit, ClassTree c) throws IOException {
        JCTree.JCModifiers mods = (JCTree.JCModifiers) c.getModifiers();
        StringBuilder out = new StringBuilder();
        for (JCTree.JCAnnotation annotation : mods.annotations) {
            out.append(flat(printer.print(annotation, null))).append(' ');
        }
        Entry header = unit.entries.get(c);
        if (header.start() >= 0 && header.end() > header.start()) {
            String text = unit.text.substring((int) header.start(), (int) header.end());
            List<long[]> ranges = unit.annotations.getOrDefault(c, List.of());
            StringBuilder keywords = new StringBuilder(text);
            for (int i = ranges.size() - 1; i >= 0; i--) {
                long[] r = ranges.get(i);
                int from = (int) (r[0] - header.start());
                int to = (int) (r[1] - header.start());
                if (from >= 0 && to <= keywords.length() && from < to) {
                    keywords.replace(from, to, " ");
                }
            }
            String kept = flat(withoutComments(keywords.toString()));
            long cleared = unit.flags.getOrDefault(c, 0L) & ~mods.flags;
            for (int i = 0; i < KEYWORD_FLAGS.length; i++) {
                if ((cleared & KEYWORD_FLAGS[i]) != 0) {
                    kept = kept.replaceAll("(?<![\\w-])" + java.util.regex.Pattern.quote(KEYWORDS[i]) + "(?![\\w-])", " ");
                }
            }
            out.append(kept).append(' ');
        }
        long added = mods.flags & ~unit.flags.getOrDefault(c, 0L);
        for (int i = 0; i < KEYWORD_FLAGS.length; i++) {
            if ((added & KEYWORD_FLAGS[i]) != 0) {
                out.append(KEYWORDS[i]).append(' ');
            }
        }
        return out.toString().replaceAll(" +", " ").strip() + " ";
    }

    private static long flags(Tree member) {
        ModifiersTree mods;
        if (member instanceof MethodTree m) {
            mods = m.getModifiers();
        } else if (member instanceof VariableTree v) {
            mods = v.getModifiers();
        } else if (member instanceof ClassTree c) {
            mods = c.getModifiers();
        } else {
            return 0;
        }
        return ((JCTree.JCModifiers) mods).flags;
    }

    private static boolean component(Tree member) {
        return member instanceof VariableTree && (flags(member) & RECORD) != 0;
    }

    private static String withoutComments(String s) {
        StringBuilder out = new StringBuilder(s.length());
        int i = 0;
        while (i < s.length()) {
            char ch = s.charAt(i);
            if (s.startsWith("\"\"\"", i)) {
                int end = s.indexOf("\"\"\"", i + 3);
                end = end < 0 ? s.length() : end + 3;
                out.append(s, i, end);
                i = end;
            } else if (ch == '"' || ch == '\'') {
                int end = i + 1;
                while (end < s.length() && s.charAt(end) != ch) {
                    end += s.charAt(end) == '\\' ? 2 : 1;
                }
                end = Math.min(end + 1, s.length());
                out.append(s, i, end);
                i = end;
            } else if (s.startsWith("//", i)) {
                while (i < s.length() && s.charAt(i) != '\n' && s.charAt(i) != '\r') {
                    i++;
                }
                out.append(' ');
            } else if (s.startsWith("/*", i)) {
                int end = s.indexOf("*/", i + 2);
                if (end < 0) {
                    out.append(s, i, s.length());
                    break;
                }
                i = end + 2;
                out.append(' ');
            } else {
                out.append(ch);
                i++;
            }
        }
        return out.toString();
    }

    private static String flat(String s) {
        return s.replace("\r\n", " ").replace('\n', ' ').replace('\r', ' ').strip();
    }

    private static String newlines(String text, long start, long end) {
        StringBuilder out = new StringBuilder();
        for (int i = (int) start; i < end && i < text.length(); i++) {
            char ch = text.charAt(i);
            if (ch == '\n' || (ch == '\r' && (i + 1 >= text.length() || text.charAt(i + 1) != '\n'))) {
                out.append('\n');
            }
        }
        return out.toString();
    }

    private static int leadingStart(String text, int start) {
        int at = start;
        while (true) {
            int i = at;
            while (i > 0 && Character.isWhitespace(text.charAt(i - 1))) {
                i--;
            }
            if (i >= 2 && text.charAt(i - 1) == '/' && text.charAt(i - 2) == '*') {
                int open = text.lastIndexOf("/*", i - 3);
                if (open < 0) {
                    return at;
                }
                at = open;
                continue;
            }
            return at;
        }
    }

    final Map<String, String> failures = new LinkedHashMap<>();
    final List<int[]> origins = new ArrayList<>();

    Map<String, String> reemit() {
        Map<String, String> out = new LinkedHashMap<>();
        List<Origins> pending = new ArrayList<>();
        for (Map.Entry<CompilationUnitTree, Unit> e : units.entrySet()) {
            try {
                List<Edit> edits = new ArrayList<>();
                for (Tree type : e.getKey().getTypeDecls()) {
                    if (type instanceof ClassTree c) {
                        visit(e.getKey(), e.getValue(), c, edits);
                    }
                }
                if (!edits.isEmpty()) {
                    Origins positions = new Origins(e.getValue().file);
                    out.put(e.getValue().path, apply(e.getValue().text, edits, positions));
                    pending.add(positions);
                }
            } catch (IOException | RuntimeException ex) {
                failures.put(e.getValue().path, ex.toString());
            }
        }
        if (!pending.isEmpty()) {
            try {
                Origins.resolve(task, pending);
                for (Origins positions : pending) {
                    origins.add(positions.encode());
                }
            } catch (RuntimeException ex) {
                failures.put(out.keySet().iterator().next(), ex.toString());
            }
        }
        return out;
    }

    boolean changed() {
        Map<String, String> texts = results();
        for (Unit unit : units.values()) {
            String text = texts.get(unit.path);
            if (text != null && !text.equals(unit.text)) {
                return true;
            }
        }
        return !failures.isEmpty();
    }

    private void visit(CompilationUnitTree cu, Unit unit, ClassTree c, List<Edit> edits)
            throws IOException {
        Entry header = unit.entries.get(c);
        if (header == null) {
            return;
        }
        if (shape(unit, c.getModifiers()) != header.shape()) {
            unit.load();
            String mods = header(cu, unit, c);
            if (header.start() >= 0 && header.end() > header.start()) {
                edits.add(new Edit((int) header.start(), (int) header.end(),
                        mods + newlines(unit.text, header.start(), header.end())));
            } else {
                int at = unit.classStarts.get(c).intValue();
                edits.add(new Edit(at, at, mods + " "));
            }
        }
        Set<Tree> present = Collections.newSetFromMap(new IdentityHashMap<>());
        Members added = new Members();
        List<Tree> changed = new ArrayList<>();
        for (Tree member : c.getMembers()) {
            present.add(member);
            Entry before = unit.entries.get(member);
            boolean implicit = member instanceof MethodTree && before != null && before.end() <= before.start()
                    && (flags(member) & (GENERATEDCONSTR | GENERATED_MEMBER)) == 0
                    && shape(unit, member) != before.shape();
            if (implicit || (before == null && !unit.members.containsKey(member))) {
                if ((flags(member) & (GENERATEDCONSTR | GENERATED_MEMBER)) != 0) {
                    continue;
                }
                String text = flat(implicit ? printer.printExplicit(member, c) : printer.print(member, c));
                added.add(member, c, text, implicit ? null : printer.members);
                continue;
            }
            long at = member instanceof ClassTree ? unit.classStarts.get(member) : before.start();
            if (!added.pieces.isEmpty() && at >= 0 && (flags(member) & ENUM) == 0
                    && !component(member)) {
                unit.load();
                int before0 = leadingStart(unit.text, (int) at);
                edits.add(new Edit(before0, before0, added.text.toString(), added.pieces));
                added = new Members();
            }
            if (member instanceof ClassTree nested) {
                visit(cu, unit, nested, edits);
                continue;
            }
            if ((flags(member) & ENUM) != 0 || before.start() < 0 || before.end() <= before.start()) {
                continue;
            }
            if (shape(unit, member) != before.shape()
                    && !(component(member) && unit.components.get(member) == componentContent(member))) {
                changed.add(member);
            }
        }
        Map<Long, List<Tree>> byStart = new LinkedHashMap<>();
        for (Tree member : unit.members.get(c)) {
            Entry before = unit.entries.get(member);
            if (before == null || before.start() < 0) {
                continue;
            }
            boolean gone = !present.contains(member);
            if (gone || changed.contains(member) || byStart.containsKey(before.start())) {
                byStart.computeIfAbsent(before.start(), k -> new ArrayList<>()).add(member);
            }
        }
        List<Tree> order = unit.members.get(c);
        if (!byStart.isEmpty()) {
            for (Tree member : order) {
                Entry before = unit.entries.get(member);
                if (before == null || before.start() < 0) {
                    continue;
                }
                List<Tree> group = byStart.get(before.start());
                if (group == null) {
                    continue;
                }
                for (Tree other : order) {
                    Entry o = unit.entries.get(other);
                    if (other != member && o != null && o.start() >= 0 && sharesModifiers(member, other)
                            && !group.contains(other)) {
                        group.add(other);
                    }
                }
            }
            for (List<Tree> group : byStart.values()) {
                group.sort((a, b) -> Integer.compare(order.indexOf(a), order.indexOf(b)));
            }
        }
        List<Long> starts = new ArrayList<>(byStart.keySet());
        Collections.sort(starts);
        long covered = -1;
        for (Long start : starts) {
            unit.load();
            List<Tree> group = byStart.get(start);
            long end = start;
            Members kept = new Members();
            for (Tree member : group) {
                Entry before = unit.entries.get(member);
                end = Math.max(end, before.end());
                if (present.contains(member)) {
                    kept.add(member, c, flat(printer.print(member, c)), printer.members);
                }
            }
            if (start < covered) {
                continue;
            }
            covered = end;
            if (group.size() == 1 && present.contains(group.get(0))) {
                int first = LinePretty.lineOf(unit.lineStarts, start);
                int last = LinePretty.lineOf(unit.lineStarts, end);
                String text = printer.printLines(group.get(0), c, unit.lineStarts, first, last);
                edits.add(new Edit(start.intValue(), (int) end, text,
                        List.of(new Piece((JCTree) group.get(0), c, 0, text, null))));
                continue;
            }
            edits.add(new Edit(start.intValue(), (int) end,
                    kept.text.toString().strip() + newlines(unit.text, start, end), kept.pieces));
        }
        if (!added.pieces.isEmpty()) {
            unit.load();
            long close = positions.getEndPosition(cu, c) - 1;
            if (close >= 0) {
                edits.add(new Edit((int) close, (int) close, added.text.insert(0, ' ').toString(),
                        added.pieces.stream()
                                .map(p -> new Piece(p.tree(), p.owner(), p.offset() + 1, p.text(), p.members()))
                                .toList()));
            }
        }
    }

    private static boolean sharesModifiers(Tree a, Tree b) {
        return a instanceof VariableTree va && b instanceof VariableTree vb && va.getModifiers() == vb.getModifiers();
    }

    private static String apply(String text, List<Edit> edits, Origins positions) {
        edits.sort((a, b) -> a.start() != b.start() ? Integer.compare(a.start(), b.start())
                : Integer.compare(a.end(), b.end()));
        StringBuilder out = new StringBuilder(text.length() + 1024);
        int at = 0;
        for (Edit edit : edits) {
            if (edit.start() < at) {
                continue;
            }
            positions.copied(out.length(), at, edit.start() - at);
            out.append(text, at, edit.start());
            for (Piece piece : edit.pieces()) {
                positions.printed(piece.tree(), (JCTree.JCClassDecl) piece.owner(), out.length() + piece.offset(),
                        piece.text(), piece.members());
            }
            out.append(edit.text());
            at = edit.end();
        }
        positions.copied(out.length(), at, text.length() - at);
        out.append(text, at, text.length());
        return out.toString();
    }

    static final class Printer {
        static Printer create() {
            return LinePretty.available() ? new Printer() : null;
        }

        private static String source(String text) {
            return text.replace("/*missing*/ ", "var ");
        }

        int[] members;

        String print(Tree tree, ClassTree owner) throws IOException {
            StringWriter out = new StringWriter();
            LinePretty pretty = new LinePretty(out, (JCTree.JCClassDecl) owner, null, 0, 0);
            pretty.members = tree instanceof JCTree.JCClassDecl c ? c.defs : null;
            if (owner != null) {
                pretty.printStat((JCTree) tree);
            } else {
                pretty.printExpr((JCTree) tree);
            }
            String printed = out.toString();
            String text = source(printed);
            members = text == printed ? pretty.spans : null;
            if (members != null) {
                int blank = 0;
                while (Character.isWhitespace(text.charAt(blank))) {
                    blank++;
                }
                for (int i = 0; i < members.length; i++) {
                    members[i] -= blank;
                }
            }
            return text;
        }

        String printExplicit(Tree tree, ClassTree owner) throws IOException {
            StringWriter out = new StringWriter();
            LinePretty pretty = new LinePretty(out, (JCTree.JCClassDecl) owner, null, 0, 0);
            pretty.explicit = true;
            pretty.printStat((JCTree) tree);
            return source(out.toString());
        }

        String printLines(Tree tree, ClassTree owner, int[] lineStarts, int first, int last) throws IOException {
            StringWriter out = new StringWriter();
            LinePretty pretty = new LinePretty(out, (JCTree.JCClassDecl) owner, lineStarts, first, last);
            pretty.printStat((JCTree) tree);
            StringBuilder text = new StringBuilder(source(out.toString()).stripTrailing());
            for (int line = pretty.line(); line < last; line++) {
                text.append('\n');
            }
            return text.toString();
        }
    }
}
