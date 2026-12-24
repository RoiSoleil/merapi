package patternlines;
public class Asserts {
    static int k = 1;
    static void a(int a) {
        assert a
            > k : "x";
        assert a
            > k;
        assert a > 0
            && k
              > 0 : "x"
                + a;
        assert a > k : "x"
            .length();
    }
    static void b(Object o) {
        assert !(o
            instanceof String s) : o;
        assert o
            instanceof String : o;
        assert o
            instanceof String t && t
              .length() > 3
            : "x";
    }
    public static String run() { return ""; }
}
