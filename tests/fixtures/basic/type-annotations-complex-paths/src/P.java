import java.lang.annotation.*;
import java.util.List;
import java.util.Map;
import java.util.function.*;
interface Tri<P, Q, R> { Object apply(P a, Q b, R c); }
class P {
    void mref(Object o) {
        IntFunction<String[]> a1 = @TA String[] :: new;
        IntFunction<String[]> a2 = String @TB [] :: new;
        IntFunction<String[][]> a4 = @TA String[][] :: new;
        IntFunction<String[][]> a5 = String @TB [][] :: new;
        IntFunction<String[][]> a6 = String[] @TB [] :: new;
        Supplier<Object> r1 = ((@TA String @TB []) o) :: clone;
    }
    boolean inst(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        return o instanceof @TA String @TB [] || o instanceof @TB String[][];
    }
    Object arr(int n, int m) {
        Object a = new @TA String @TB [n];
        Object b = new String @TA [n] @TB [m];
        Object c = new @TC @TA String[n];
        return new @TA String @TB [n][];
    }
    @Rep @Rep String @Rep [] field;
    @Rep @Rep String @Rep [] ret() { return null; }
    void rep() {
        @Rep @Rep String @Rep [] @Rep [] local = null;
        Object o = (@Rep @Rep String @Rep []) null;
        Object p = new @Rep @Rep String @Rep [2];
    }
    void multi() {
        @TA int @TB [] x = null, y = null;
        @TB String @TA [] a = null, b = null;
        @TA String[] p = null, q = null;
    }
    Function<String[], String> fieldLambda = (@TA String @TB [] s) -> s[0];
    Function<List<String>, String> fieldLambdaSur = (@TA List<@TB String> s) -> s.get(0);
    Function<String[][], String> fieldLambdaMulti = (@TA String @TB [] @TC [] s) -> s[0][0];
    Function<List<String>[], String> fieldLambdaTaDim = (@TA List<@TB String> @TC [] s) -> s[0].get(0);
    Function<List<String>[], String> fieldLambdaTargDim = (List<@TB String> @TC [] s) -> s[0].get(0);
    Function<List<String[]>, String> fieldLambdaNested = (@TA List<@TB String @TC []> s) -> s.get(0)[0];
    Function<String[][][], String> fieldLambdaMulti3 = (@TA String @TB [] @TC [] @TD [] s) -> s[0][0][0];
    Function<Map<String, Integer>, String> fieldLambdaSiblings = (@TA Map<@TB String, @TC Integer> s) -> "";
    Function<String[], String> fieldLambdaSamePath = (@TA String @TB @TC [] s) -> s[0];
    Function<String[][], String> fieldLambdaDeclDim = (@TA String[] @TB [] s) -> s[0][0];
    static Function<List<String>, String> staticLambdaSur = (@TA List<@TB String> s) -> s.get(0);
    BiFunction<String[], String[], String> fieldBiBoth = (@TA String @TB [] a, @TC String @TD [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiPrecOnly = (@TA String[] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiDimsOnly = (String @TA [] a, String @TB [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiSecondPrecOnly = (String[] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiSecondBoth = (String[] a, @TC String @TD [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiFirstBothSecondPrecOnly = (@TA String @TB [] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[][], String[], String> fieldBiMultiBoth = (@TA String @TB [] @TC [] a, @TD String @TA [] b) -> a[0][0] + b[0];
    BiFunction<List<String>, String[], String> fieldBiTargBoth = (@TA List<@TB String> a, @TC String @TD [] b) -> a.get(0) + b[0];
    Tri<String[], String[], String[]> fieldTriBoth = (@TA String @TB [] a, @TC String @TD [] b, @TE String @TF [] c) -> a[0] + b[0] + c[0];
    BiFunction<String[], String[], String> localBiBoth() {
        BiFunction<String[], String[], String> f = (@TA String @TB [] a, @TC String @TD [] b) -> a[0] + b[0];
        return f;
    }
    Function<String[], String> localLambda() {
        Function<String[], String> l = (@TA String @TB [] s) -> s[0];
        return l;
    }
    Function<List<String>, String> localLambdaSur() {
        return (@TA List<@TB String> s) -> s.get(0);
    }
    Object castNull() { return (@TA String @TB []) null; }
    @TA @TB String dupField;
    @TA @TB String dupRet() { return null; }
    String dupParams(@TA @TB String p, @TA @TB @TC String q) {
        @TA @TB String local2 = null;
        @TA @TB @TC String local3 = null;
        @TA @TB String[] localArr = null;
        @TA @TB List<@TC String> mixed = null;
        @TA String @TB [] dims = null;
        return local2 + local3 + p + q;
    }
    void dupMulti() {
        @TA @TB String a = null, b = null;
        @TA List<@TB @TC String> x = null, y = null;
    }
    void dupForEach(List<String> l) {
        for (@TA @TB String s : l) {
            s.length();
        }
    }
    boolean dupPattern(Object o) {
        if (o instanceof @TA @TB String p) return p.length() > 0;
        return false;
    }
    boolean flowAnd(Object o) {
        return o instanceof @TA String @TB [] p && p.length > 0;
    }
    boolean flowOrRightAnd(Object o) {
        return o instanceof Integer || (o instanceof @TA String @TB [] p && p.length > 0);
    }
    boolean flowOrRightStandalone(Object o) {
        return o instanceof Integer || o instanceof @TA String @TB [] p;
    }
    boolean flowOrLeftUnused(Object o) {
        return o instanceof @TA String @TB [] p || o instanceof Integer;
    }
    boolean flowTernary(Object o) {
        return o instanceof @TA String @TB [] p ? p.length > 0 : false;
    }
    boolean flowWhile(Object o) {
        int n = 0;
        while (o instanceof @TA String @TB [] p && p.length > 0) { n += p.length; break; }
        return n > 0;
    }
    boolean flowNegPreserved(Object o) {
        if (!(o instanceof @TA String @TB [] p)) return false;
        return p.length > 0;
    }
    boolean flowNegPreservedDup(Object o) {
        if (!(o instanceof @TA @TB String p)) return false;
        return p.length() > 0;
    }
    boolean flowIfOrCond(Object o) {
        if (o instanceof @TA String @TB [] p || o instanceof Integer) return true;
        return false;
    }
    boolean flowIfOrRight(Object o) {
        if (o instanceof Integer || (o instanceof @TA String @TB [] p && p.length > 0)) return true;
        return false;
    }
    boolean flowWhileTryFin(Object o) {
        int n = 0;
        while (o instanceof @TA String @TB [] p && p.length > 0) {
            try { n += p.length; } finally { n++; }
        }
        return n > 0;
    }
    boolean tryFinPatBefore(Object o) {
        if (o instanceof @TA String @TB [] p) {
            try { return p.length > 0; } finally { }
        }
        return false;
    }
    boolean tryFinPatInside(Object o) {
        try {
            if (o instanceof @TA String @TB [] p) return p.length > 0;
        } finally { }
        return false;
    }
    void assertPatAnd(Object o) {
        assert o instanceof @TA String @TB [] p && p.length > 0;
    }
    void assertPatOrRight(Object o, boolean b) {
        assert b || o instanceof @TA String @TB [] p && p.length > 0;
    }
    void assertPatNot(Object o) {
        assert !(o instanceof @TA String @TB [] p && p.length > 0);
    }
    void assertPatOrRightStandalone(Object o) {
        assert o instanceof Integer || o instanceof @TA String @TB [] p;
    }
    void dupResource() {
        try (@TA @TB RL r = new RL()) {
        } catch (Exception e) {
        }
    }
    void dupLambdaBody() {
        Runnable r = () -> { @TA @TB String inner = null; };
    }
    static class RL implements AutoCloseable {
        public void close() {
        }
    }
    void qualMref() {
        IntFunction<Outer.Inner[]> q1 = @TA Outer.Inner[] :: new;
        IntFunction<Outer.Inner[][]> q2 = @TA Outer.Inner[][] :: new;
        IntFunction<Outer.Inner[]> qDims = Outer.Inner @TB [] :: new;
        IntFunction<Outer.Mid.Deep[]> qDeep = @TA Outer.Mid.Deep[] :: new;
        IntFunction<Outer.NonStatic[]> qNS = @TA Outer.NonStatic[] :: new;
    }
    Object qualLocal() {
        @TA Outer.NonStatic[] v = null;
        return v;
    }
    Object qualCast(Object o) { return (@TA Outer.NonStatic[]) o; }
    Object qualCreated(int n) { return new @TA Outer.NonStatic[n]; }
    boolean qualInst(Object o) {
        if (o instanceof @TA Outer.NonStatic[] p) return p.length > 0;
        return false;
    }
    BiFunction<String[], String[], String> fieldBiVarBoth = (@TA String @TB [] a, @TC String... rest) -> a[0] + rest[0];
    BiFunction<List<String>, String[], String> fieldBiVarInnerFirst = (@TA List<@TB String> a, @TC String... rest) -> a.get(0) + rest[0];
    BiFunction<String[], List<String>[], String> fieldBiVarTarg = (@TA String @TB [] a, @TC List<@TD String>... rest) -> a[0] + rest[0].get(0);
    BiFunction<String[], String[][], String> fieldBiVarPrecDims = (@TA String @TB [] a, @TC String @TD []... rest) -> a[0] + rest[0][0];
    Function<String[], String> fieldFnVar = (@TA String... all) -> all[0];
    BiFunction<String[], String[], String> fieldBiVarAnnoArr = (@TA String @TB [] a, String @TC ... rest) -> a[0] + rest[0];
    Tri<String[], String[], String[]> fieldTriVar = (@TA String @TB [] a, String[] b, @TC String... rest) -> a[0] + b[0] + rest[0];
    Object localBiVar() {
        BiFunction<String[], String[], String> f = (@TA String @TB [] a, @TC String... rest) -> a[0] + rest[0];
        return f;
    }
}
class PCap {
    String capParams() {
        @TA String s = "x";
        @TA List<String> l = List.of(s);
        Supplier<String> f = () -> s + l.get(0);
        Function<String, String> g = (@TB String t) -> t + s;
        BiFunction<String, String, String> h = (@TB String a, @TC String b) -> a + b + s;
        return f.get() + g.apply("y") + h.apply("a", "b");
    }
    String capNested() {
        @TA String s = "x";
        Function<String, String> outer = (@TB String t) -> {
            Function<String, String> inner = (@TC String u) -> u + t + s;
            return inner.apply("z");
        };
        return outer.apply("y");
    }
    String capThis() {
        @TA String s = "x";
        Function<String, String> f = (@TB String t) -> t + s + toString();
        return f.apply("y");
    }
}
class Outer {
    static class Inner {
    }
    class NonStatic {
    }
    static class Mid {
        static class Deep {
        }
    }
}
