import java.util.*;

class W {
    static <T> T id(T t) { return t; }
    static <T> T head(List<T> l) { return l.get(0); }
    static String o(Object a) { return "Object"; }
    static String o(String a) { return "String"; }
    static String o(char[] a) { return "char[]"; }
    static String o(int a) { return "int"; }
    static String o(Object... a) { return "Object..."; }
    static String v(int... a) { return "int..."; }
    static String v(Object... a) { return "Object..."; }

    public static void main(String[] args) {
        List raw = new ArrayList(List.of("b"));
        boolean b = args.length == 0;
        System.out.println(String.valueOf(head(id(raw))));
        System.out.println(new StringBuilder().append(head(id(raw))).insert(0, head(Objects.requireNonNull(raw))));
        System.out.println(head(id(raw)));
        System.out.println(Arrays.asList(head(b ? raw : id(raw)), 1));
        System.out.println(o(head(id(raw))) + o(id(raw)) + o(head(b ? raw : raw)) + o(head(id(raw)), 1));
        System.out.println(v(head(id(raw))) + v(id(1)) + v(head(id(List.of(1)))) + v(id(raw), 2));
    }
}
