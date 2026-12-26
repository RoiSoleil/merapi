import java.util.*;
class Main<E> implements java.io.Serializable {
    String<int> a;
    String<Integer> a2;
    void m(Collection<? extends E> c, Object o, String... all) {
        String s = (String) c;
        Integer i = (Integer) (Iterable<? super E>) c;
        String all = "";
        take(new byte[] { 1 });
        take(new byte[1]);
        take(new char[][] { });
        int x = switch (i) { default -> "a"; };
        int y = o == null ? switch (i) { default: yield "b"; } : 1;
        Class k = null; k.getMethod("x");
    }
    void take(long[] l) { }
    static int n;
    private final List<E> list = null;
    E first;
    E get() { return first; }
    void use() { E first = this.first; Object z = list; }
}
record Rec(String s) { Rec() { this(s.length() + ""); } static int z() { return s.length(); } }
