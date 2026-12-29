package org.merapi.bridge;

import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.Pretty;
import com.sun.tools.javac.tree.TreeInfo;
import com.sun.tools.javac.util.List;
import java.io.IOException;
import java.io.StringWriter;
import java.io.UncheckedIOException;
import java.io.Writer;
import java.lang.reflect.Field;

final class LinePretty extends Pretty {
    private static final long GENERATEDCONSTR = 1L << 36;
    private static final long VARARGS = 1L << 34;
    private static final long COMPACT_RECORD = 1L << 51;
    private static final long RECORD = 1L << 61;
    private static final Field ENCL_CLASS_NAME = field("enclClassName");
    private static final Field PREC = field("prec");

    private final Writer out;
    private JCTree.JCClassDecl owner;
    private final int[] lineStarts;
    private int line;
    private final int lastLine;
    private JCTree.JCBlock block;
    private List<? extends JCTree> blockStats;
    private long blockEnd = -1;
    boolean explicit;
    List<JCTree> members;
    int[] spans;

    LinePretty(Writer out, JCTree.JCClassDecl owner, int[] lineStarts, int firstLine, int lastLine) {
        super(out, true);
        width = 0;
        this.out = out;
        this.lineStarts = lineStarts;
        this.line = firstLine;
        this.lastLine = lastLine;
        enter(owner);
    }

    private void enter(JCTree.JCClassDecl owner) {
        this.owner = owner;
        try {
            ENCL_CLASS_NAME.set(this, owner == null ? null : owner.name);
        } catch (IllegalAccessException e) {
            throw new IllegalStateException(e);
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

    private static Symbol.RecordComponent component(JCTree.JCVariableDecl field) {
        if (field.sym != null && field.sym.owner instanceof Symbol.ClassSymbol record) {
            for (Symbol.RecordComponent component : record.getRecordComponents()) {
                if (component.name == field.name) {
                    return component;
                }
            }
        }
        return null;
    }

    static List<JCTree.JCAnnotation> componentAnnotations(JCTree.JCVariableDecl field) {
        Symbol.RecordComponent component = component(field);
        List<JCTree.JCAnnotation> declared = component == null ? List.nil() : component.getOriginalAnnos();
        if (declared.isEmpty()) {
            return field.mods.annotations;
        }
        java.util.List<Long> known = new java.util.ArrayList<>();
        for (JCTree.JCAnnotation annotation : declared) {
            known.add(Reemitter.content(annotation));
        }
        for (JCTree.JCAnnotation annotation : field.mods.annotations) {
            if (!known.remove((Object) Reemitter.content(annotation))) {
                declared = declared.append(annotation);
            }
        }
        return declared;
    }

    static boolean isVarargs(JCTree.JCVariableDecl field) {
        if ((field.mods.flags & VARARGS) != 0) {
            return true;
        }
        Symbol.RecordComponent component = component(field);
        return component != null && component.isVarargs();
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
        if (block != null && tree != null && Reemitter.implicitSuper(block, tree)) {
            return;
        }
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
    public void visitMethodDef(JCTree.JCMethodDecl tree) {
        if ((tree.mods.flags & COMPACT_RECORD) == 0) {
            super.visitMethodDef(tree);
            return;
        }
        try {
            printExpr(tree.mods);
            print(owner.name);
            if (explicit) {
                explicit = false;
                print("(");
                printExprs(tree.params);
                print(") {");
                printStats(tree.body.stats);
                for (JCTree.JCVariableDecl parameter : tree.params) {
                    print(" this." + parameter.name + " = " + parameter.name + ";");
                }
                print(" }");
                return;
            }
            print(" ");
            printStat(tree.body);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    @Override
    public void visitClassDef(JCTree.JCClassDecl tree) {
        JCTree.JCClassDecl outer = owner;
        try {
            if ((tree.mods.flags & RECORD) == 0) {
                owner = tree;
                super.visitClassDef(tree);
            } else {
                enter(tree);
                printRecord(tree);
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        } finally {
            enter(outer);
        }
    }

    private void printRecord(JCTree.JCClassDecl tree) throws IOException {
        List<JCTree.JCVariableDecl> components = List.nil();
        List<JCTree> members = List.nil();
        for (JCTree member : tree.defs) {
            if (member instanceof JCTree.JCVariableDecl field && (field.mods.flags & RECORD) != 0) {
                components = components.append(field);
            } else if (!(member instanceof JCTree.JCMethodDecl method) || (method.mods.flags & GENERATEDCONSTR) == 0) {
                members = members.append(member);
            }
        }
        printExpr(tree.mods);
        print("record ");
        print(tree.name);
        printTypeParameters(tree.typarams);
        print("(");
        printExprs(components);
        print(")");
        if (tree.implementing.nonEmpty()) {
            print(" implements ");
            printExprs(tree.implementing);
        }
        print(" {");
        for (JCTree member : members) {
            print(" ");
            printStat(member);
        }
        print(" }");
    }

    @Override
    public void visitVarDef(JCTree.JCVariableDecl tree) {
        if ((tree.mods.flags & RECORD) == 0) {
            super.visitVarDef(tree);
            return;
        }
        try {
            printAnnotations(componentAnnotations(tree));
            if (!isVarargs(tree)) {
                printExpr(tree.vartype);
                print(" ");
            } else {
                JCTree type = tree.vartype;
                if (type instanceof JCTree.JCAnnotatedType annotated) {
                    printExpr(((JCTree.JCArrayTypeTree) annotated.underlyingType).elemtype);
                    print(" ");
                    printTypeAnnotations(annotated.annotations);
                } else {
                    printExpr(((JCTree.JCArrayTypeTree) type).elemtype);
                }
                print("... ");
            }
            print(tree.name);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    @Override
    public void visitBlock(JCTree.JCBlock tree) {
        List<? extends JCTree> saved = blockStats;
        JCTree.JCBlock savedBlock = block;
        block = tree;
        long savedEnd = blockEnd;
        blockStats = tree.stats;
        blockEnd = TreeInfo.endPos(tree);
        try {
            super.visitBlock(tree);
        } finally {
            block = savedBlock;
            blockStats = saved;
            blockEnd = savedEnd;
        }
    }

    @Override
    public void printStats(List<? extends JCTree> trees) throws IOException {
        if (trees == members && spans == null) {
            StringBuffer text = ((StringWriter) out).getBuffer();
            int[] found = new int[2 * trees.size()];
            spans = found;
            int i = 0;
            for (JCTree member : trees) {
                found[i++] = text.length();
                printStat(member);
                found[i++] = text.length();
                println();
            }
            return;
        }
        super.printStats(trees);
        if (trees == blockStats && blockEnd > 0) {
            reach(blockEnd);
        }
    }

    @Override
    public void visitCase(JCTree.JCCase tree) {
        if (!(tree.body instanceof JCTree.JCExpression)) {
            super.visitCase(tree);
            return;
        }
        try {
            if (tree.labels.size() == 1 && tree.labels.head instanceof JCTree.JCDefaultCaseLabel) {
                print("default");
            } else {
                print("case ");
                printExprs(tree.labels);
            }
            if (tree.guard != null) {
                print(" when ");
                printExpr(tree.guard);
            }
            print(" -> ");
            JCTree.JCStatement first = tree.stats.head;
            printExpr(first instanceof JCTree.JCYield yield ? yield.value
                    : ((JCTree.JCExpressionStatement) first).expr);
            print(";");
        } catch (IOException e) {
            throw new UncheckedIOException(e);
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
