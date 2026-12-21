package org.merapi.bridge;

import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.Pretty;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.util.List;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.io.Writer;
import java.lang.reflect.Field;

final class LinePretty extends Pretty {
    private static final Field ENCL_CLASS_NAME = field("enclClassName");
    private static final Field PREC = field("prec");

    private final Writer out;
    private final int[] lineStarts;
    private int line;
    private final int lastLine;
    private List<? extends JCTree> blockStats;
    private long blockEnd = -1;

    LinePretty(Writer out, JCTree.JCClassDecl owner, int[] lineStarts, int firstLine, int lastLine) {
        super(out, true);
        this.out = out;
        this.lineStarts = lineStarts;
        this.line = firstLine;
        this.lastLine = lastLine;
        if (owner != null && ENCL_CLASS_NAME != null) {
            try {
                ENCL_CLASS_NAME.set(this, owner.name);
            } catch (IllegalAccessException e) {
                throw new IllegalStateException(e);
            }
        }
    }

    static boolean available() {
        return ENCL_CLASS_NAME != null && PREC != null;
    }

    private static Field field(String name) {
        try {
            Field field = Pretty.class.getDeclaredField(name);
            field.setAccessible(true);
            return field;
        } catch (ReflectiveOperationException | RuntimeException e) {
            return null;
        }
    }

    static int[] lineStarts(String text) {
        int length = text.length();
        int[] starts = new int[Math.max(2, length / 32 + 2)];
        int size = 1;
        int i = 0;
        while (i < length) {
            char c = text.charAt(i);
            if (c == '\r' && i + 1 < length && text.charAt(i + 1) == '\n') {
                i += 2;
            } else if (c == '\n' || c == '\r') {
                i++;
            } else {
                i++;
                continue;
            }
            if (size == starts.length) {
                starts = java.util.Arrays.copyOf(starts, starts.length * 2);
            }
            starts[size++] = i;
        }
        return size == starts.length ? starts : java.util.Arrays.copyOf(starts, size);
    }

    static int lineOf(int[] starts, long position) {
        int lo = 0;
        int hi = starts.length - 1;
        while (lo < hi) {
            int mid = (lo + hi + 1) >>> 1;
            if (starts[mid] <= position) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return lo;
    }

    int line() {
        return line;
    }

    private void reach(long position) throws IOException {
        if (lineStarts == null || position < 0) {
            return;
        }
        int target = Math.min(lineOf(lineStarts, position), lastLine);
        while (line < target) {
            out.write('\n');
            line++;
        }
    }

    @Override
    public void println() throws IOException {
        out.write(' ');
    }

    @Override
    public void printStat(JCTree tree) throws IOException {
        if (tree != null) {
            reach(TreeInfo.getStartPos(tree));
        }
        super.printStat(tree);
    }

    @Override
    public void printExpr(JCTree tree, int prec) throws IOException {
        if (tree != null) {
            reach(TreeInfo.getStartPos(tree));
        }
        super.printExpr(tree, prec);
    }

    @Override
    public void visitBlock(JCTree.JCBlock tree) {
        List<? extends JCTree> saved = blockStats;
        long savedEnd = blockEnd;
        blockStats = tree.stats;
        blockEnd = TreeInfo.endPos(tree);
        try {
            super.visitBlock(tree);
        } finally {
            blockStats = saved;
            blockEnd = savedEnd;
        }
    }

    @Override
    public void printStats(List<? extends JCTree> trees) throws IOException {
        super.printStats(trees);
        if (trees == blockStats && blockEnd > 0) {
            reach(blockEnd);
        }
    }

    @Override
    public void visitBinary(JCTree.JCBinary tree) {
        try {
            int context = PREC.getInt(this);
            int own = TreeInfo.opPrec(tree.getTag());
            if (own < context) {
                out.write('(');
            }
            printExpr(tree.lhs, own);
            out.write(' ');
            reach(tree.pos);
            print(operatorName(tree.getTag()));
            out.write(' ');
            printExpr(tree.rhs, own + 1);
            if (own < context) {
                out.write(')');
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        } catch (IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
    }

    @Override
    public void visitSelect(JCTree.JCFieldAccess tree) {
        try {
            printExpr(tree.selected, TreeInfo.postfixPrec);
            reach(tree.pos);
            print(".");
            print(tree.name);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
}
