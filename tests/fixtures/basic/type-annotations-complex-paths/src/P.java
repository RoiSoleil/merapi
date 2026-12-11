import java.lang.annotation.*;
import java.util.function.*;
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
    Function<String[], String> localLambda() {
        Function<String[], String> l = (@TA String @TB [] s) -> s[0];
        return l;
    }
    Object castNull() { return (@TA String @TB []) null; }
}
