package org.merapi.bridge;

import com.sun.source.tree.ClassTree;
import com.sun.source.tree.CompilationUnitTree;
import com.sun.source.tree.MethodTree;
import com.sun.source.tree.ModifiersTree;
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

    private static final class Shape extends TreeScanner<Void, Void> {
        long hash = 17;

        void reset() {
            hash = 17;
        }

        void mix(long value) {
            hash = (hash ^ value) * 0x100000001b3L;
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
                shape.mix(System.identityHashCode(method.body.stats));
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

    private record Edit(int start, int end, String text) {
    }

    private final SourcePositions positions;
    private final Map<CompilationUnitTree, Unit> units = new LinkedHashMap<>();
    private final Printer printer;
    private final Shape scanner = new Shape();

    Reemitter(JavacTask task) {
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

    Map<String, String> reemit() {
        Map<String, String> out = new LinkedHashMap<>();
        for (Map.Entry<CompilationUnitTree, Unit> e : units.entrySet()) {
            try {
                List<Edit> edits = new ArrayList<>();
                for (Tree type : e.getKey().getTypeDecls()) {
                    if (type instanceof ClassTree c) {
                        visit(e.getKey(), e.getValue(), c, edits);
                    }
                }
                if (!edits.isEmpty()) {
                    out.put(e.getValue().path, apply(e.getValue().text, edits));
                }
            } catch (IOException | RuntimeException ex) {
                failures.put(e.getValue().path, ex.toString());
            }
        }
        return out;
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
        StringBuilder added = new StringBuilder();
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
                added.append(' ')
                        .append(flat(implicit ? printer.printExplicit(member, c) : printer.print(member, c)));
                continue;
            }
            long at = member instanceof ClassTree ? unit.classStarts.get(member) : before.start();
            if (added.length() > 0 && at >= 0 && (flags(member) & ENUM) == 0
                    && !component(member)) {
                unit.load();
                int before0 = leadingStart(unit.text, (int) at);
                edits.add(new Edit(before0, before0, added.toString().strip() + " "));
                added.setLength(0);
            }
            if (member instanceof ClassTree nested) {
                visit(cu, unit, nested, edits);
                continue;
            }
            if ((flags(member) & ENUM) != 0 || before.start() < 0 || before.end() <= before.start()) {
                continue;
            }
            if (shape(unit, member) != before.shape()) {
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
            StringBuilder text = new StringBuilder();
            for (Tree member : group) {
                Entry before = unit.entries.get(member);
                end = Math.max(end, before.end());
                if (present.contains(member)) {
                    text.append(flat(printer.print(member, c))).append(' ');
                }
            }
            if (start < covered) {
                continue;
            }
            covered = end;
            if (group.size() == 1 && present.contains(group.get(0))) {
                int first = LinePretty.lineOf(unit.lineStarts, start);
                int last = LinePretty.lineOf(unit.lineStarts, end);
                edits.add(new Edit(start.intValue(), (int) end,
                        printer.printLines(group.get(0), c, unit.lineStarts, first, last)));
                continue;
            }
            edits.add(new Edit(start.intValue(), (int) end,
                    text.toString().strip() + newlines(unit.text, start, end)));
        }
        if (added.length() > 0) {
            unit.load();
            long close = positions.getEndPosition(cu, c) - 1;
            if (close >= 0) {
                edits.add(new Edit((int) close, (int) close, added.append(' ').toString()));
            }
        }
    }

    private static boolean sharesModifiers(Tree a, Tree b) {
        return a instanceof VariableTree va && b instanceof VariableTree vb && va.getModifiers() == vb.getModifiers();
    }

    private static String apply(String text, List<Edit> edits) {
        edits.sort((a, b) -> a.start() != b.start() ? Integer.compare(a.start(), b.start())
                : Integer.compare(a.end(), b.end()));
        StringBuilder out = new StringBuilder(text.length() + 1024);
        int at = 0;
        for (Edit edit : edits) {
            if (edit.start() < at) {
                continue;
            }
            out.append(text, at, edit.start());
            out.append(edit.text());
            at = edit.end();
        }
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

        String print(Tree tree, ClassTree owner) throws IOException {
            StringWriter out = new StringWriter();
            LinePretty pretty = new LinePretty(out, (JCTree.JCClassDecl) owner, null, 0, 0);
            if (owner != null) {
                pretty.printStat((JCTree) tree);
            } else {
                pretty.printExpr((JCTree) tree);
            }
            return source(out.toString());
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
