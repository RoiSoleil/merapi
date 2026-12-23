package org.merapi.bridge;

import com.sun.source.util.JavacTask;
import com.sun.tools.javac.api.BasicJavacTask;
import com.sun.tools.javac.parser.ParserFactory;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.tree.TreeScanner;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.Log;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Set;
import java.util.TreeMap;
import javax.tools.JavaFileObject;

final class Origins {
    private static final long RECORD = 1L << 61;
    private static final int FIXED = -2;

    private record Printed(JCTree tree, int start, int from, Set<JCTree> placed) {
    }

    private static final class Uniform extends TreeScanner {
        private final int position;
        private boolean uniform = true;

        private Uniform(int position) {
            this.position = position;
        }

        static boolean test(JCTree tree) {
            Uniform scanner = new Uniform(tree.pos);
            scanner.scan(tree);
            return scanner.uniform;
        }

        @Override
        public void scan(JCTree tree) {
            if (tree == null || !uniform) {
                return;
            }
            if (tree.pos != position || TreeInfo.endPos(tree) != position) {
                uniform = false;
            } else {
                super.scan(tree);
            }
        }
    }

    private static final class Children extends TreeScanner {
        private List<JCTree> found = new ArrayList<>();

        static List<JCTree> of(JCTree tree) {
            Children children = new Children();
            tree.accept(children);
            return children.found;
        }

        @Override
        public void scan(JCTree tree) {
            if (tree != null) {
                found.add(tree);
            }
        }
    }

    private final JavaFileObject file;
    private final List<int[]> segments = new ArrayList<>();
    private final List<Printed> printed = new ArrayList<>();
    private final StringBuilder snippets = new StringBuilder();
    private final TreeMap<Integer, Integer> points = new TreeMap<>();
    private final Set<Integer> unplaced = new HashSet<>();
    private Set<JCTree> placed = Set.of();

    Origins(JavaFileObject file) {
        this.file = file;
    }

    void copied(int start, int from, int length) {
        if (length > 0) {
            segments.add(new int[] {start, from, length});
        }
    }

    private boolean placed(JCTree tree, int start, int length) {
        if (length == 0 || !Uniform.test(tree)) {
            return false;
        }
        int size = length;
        if (tree instanceof JCTree.JCMethodDecl method && normalized(method)) {
            size--;
            points.put(start + size, tree.pos);
            unplaced.add(start + size);
        }
        segments.add(new int[] {start, FIXED - tree.pos, size});
        return true;
    }

    void printed(JCTree tree, JCTree.JCClassDecl owner, int start, String text, int[] members) {
        if (placed(tree, start, text.length())) {
            return;
        }
        Set<JCTree> found = Collections.newSetFromMap(new IdentityHashMap<>());
        StringBuilder rest = new StringBuilder(text);
        if (members != null) {
            int i = 0;
            for (JCTree member : ((JCTree.JCClassDecl) tree).defs) {
                int from = members[i++];
                int to = members[i++];
                while (from < to && text.charAt(from) == ' ') {
                    from++;
                }
                if (placed(member, start + from, to - from)) {
                    found.add(member);
                    rest.replace(from, to, " ".repeat(to - from));
                }
            }
        }
        String name = owner.name.isEmpty() ? "$" : owner.name.toString();
        snippets.append((owner.mods.flags & RECORD) != 0 ? "record " + name + "() {"
                : "class " + name + " {");
        printed.add(new Printed(tree, start, snippets.length(), found));
        snippets.append(rest).append("\n;}\n");
    }

    static void resolve(JavacTask task, List<Origins> units) {
        Context context = ((BasicJavacTask) task).getContext();
        Log log = Log.instance(context);
        Log.DiagnosticHandler discard;
        try {
            discard = Log.DiscardDiagnosticHandler.class.getConstructor(Log.class).newInstance(log);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
        ParserFactory parsers = ParserFactory.instance(context);
        JavaFileObject current = log.currentSourceFile();
        try {
            for (Origins unit : units) {
                if (!unit.printed.isEmpty()) {
                    log.useSource(unit.file);
                    unit.match(parsers.newParser(unit.snippets, false, false, false).parseCompilationUnit());
                }
            }
        } finally {
            log.useSource(current);
            log.popDiagnosticHandler(discard);
        }
    }

    private void match(JCTree.JCCompilationUnit cu) {
        Iterator<Printed> next = printed.iterator();
        for (JCTree tree : cu.defs) {
            if (!(tree instanceof JCTree.JCClassDecl holder) || !next.hasNext()) {
                continue;
            }
            Printed piece = next.next();
            if (!holder.defs.isEmpty()) {
                placed = piece.placed;
                match(piece.tree, holder.defs.head, piece.start - piece.from);
            }
        }
    }

    private void match(JCTree original, JCTree parsed, int shift) {
        while (parsed instanceof JCTree.JCParens parens && !(original instanceof JCTree.JCParens)) {
            parsed = parens.expr;
        }
        while (original instanceof JCTree.JCParens parens && !(parsed instanceof JCTree.JCParens)) {
            original = parens.expr;
        }
        if (parsed instanceof JCTree.JCVariableDecl || parsed instanceof JCTree.JCMethodDecl
                || parsed instanceof JCTree.JCClassDecl) {
            points.putIfAbsent(TreeInfo.getStartPos(parsed) + shift, TreeInfo.getStartPos(original));
        }
        if (parsed instanceof JCTree.JCMethodDecl method && original instanceof JCTree.JCMethodDecl constructor
                && method.body != null && normalized(constructor)) {
            int end = TreeInfo.endPos(method.body) + shift;
            points.putIfAbsent(end, constructor.body.stats.isEmpty() ? constructor.body.pos
                    : TreeInfo.endPos(constructor.body.stats.last()));
            unplaced.add(end);
        }
        if (parsed.pos >= 0) {
            points.putIfAbsent(parsed.pos + shift, original.pos);
        }
        int end = TreeInfo.endPos(parsed);
        if (end >= 0 && end != parsed.pos) {
            points.putIfAbsent(end + shift, TreeInfo.endPos(original));
        }
        List<JCTree> from = Children.of(original);
        if (!placed.isEmpty() && original instanceof JCTree.JCClassDecl) {
            from.removeAll(placed);
        }
        List<JCTree> to = Children.of(parsed);
        if (from.size() == to.size()) {
            for (int i = 0; i < to.size(); i++) {
                match(from.get(i), to.get(i), shift);
            }
            return;
        }
        int at = 0;
        for (JCTree child : to) {
            int i = at;
            while (i < from.size() && !same(from.get(i), child)) {
                i++;
            }
            if (i < from.size()) {
                match(from.get(i), child, shift);
                at = i + 1;
            } else {
                place(child, TreeInfo.getStartPos(original), shift);
            }
        }
    }

    private static boolean normalized(JCTree.JCMethodDecl method) {
        if (method.restype != null || method.body == null
                || TreeInfo.endPos(method.body) != method.body.pos) {
            return false;
        }
        for (JCTree.JCStatement statement : method.body.stats) {
            if (statement instanceof JCTree.JCExpressionStatement s && s.expr instanceof JCTree.JCMethodInvocation call
                    && call.meth instanceof JCTree.JCIdent name && name.name.contentEquals("this")) {
                return false;
            }
        }
        return true;
    }

    private void place(JCTree parsed, int position, int shift) {
        if (parsed.pos >= 0) {
            points.putIfAbsent(parsed.pos + shift, position);
        }
        for (JCTree child : Children.of(parsed)) {
            place(child, position, shift);
        }
    }

    private static boolean same(JCTree a, JCTree b) {
        if (a.getTag() != b.getTag()) {
            return false;
        }
        if (a instanceof JCTree.JCMethodDecl m) {
            return m.name.contentEquals(((JCTree.JCMethodDecl) b).name)
                    && m.params.size() == ((JCTree.JCMethodDecl) b).params.size();
        }
        if (a instanceof JCTree.JCVariableDecl v) {
            return v.name.contentEquals(((JCTree.JCVariableDecl) b).name);
        }
        return !(a instanceof JCTree.JCClassDecl c) || c.name.contentEquals(((JCTree.JCClassDecl) b).name);
    }

    private int exact(int[] out, int size, java.util.Map.Entry<Integer, Integer> point) {
        out[size] = point.getKey();
        out[size + 1] = point.getValue();
        out[size + 2] = unplaced.contains(point.getKey()) ? -1 : 0;
        return size + 3;
    }

    int[] encode() {
        int[] out = new int[3 * (segments.size() + points.size())];
        int size = 0;
        Iterator<java.util.Map.Entry<Integer, Integer>> exact = points.entrySet().iterator();
        java.util.Map.Entry<Integer, Integer> point = exact.hasNext() ? exact.next() : null;
        for (int[] segment : segments) {
            while (point != null && point.getKey() < segment[0]) {
                size = exact(out, size, point);
                point = exact.hasNext() ? exact.next() : null;
            }
            for (int value : segment) {
                out[size++] = value;
            }
        }
        while (point != null) {
            size = exact(out, size, point);
            point = exact.hasNext() ? exact.next() : null;
        }
        return out;
    }
}
