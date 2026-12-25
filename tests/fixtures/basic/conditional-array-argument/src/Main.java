class Main {
    static final boolean T = true;

    static class Box<X> {
        X value;
    }

    static int count(Object... o) {
        return o == null ? -1 : o.length;
    }

    static void arrays(String[] sa) {
        System.out.println(count((T ? (String[]) null : sa)) + " " + count(T ? sa : null) + " " + count((T ? null : sa)));
        Object[] o = T ? sa : new Object[0];
        System.out.println(o.length);
    }

    static void nulls(String s) {
        System.out.println(null != (T ? ((null)) : s) ? 1 : 2);
        if (!(null == (T ? ((null)) : s))) System.out.println(3); else System.out.println(4);
        boolean b = null != (T ? (null) : s);
        System.out.println(b);
        System.out.println(s == (null) ? 5 : 6);
    }

    static void append(Box<String> b, Box<? extends String> w) {
        b.value += "a";
        b.value += b.value + 1;
        String s = b.value += 'c';
        System.out.println(s + b.value + w.value);
    }

    public static void main(String[] args) {
        arrays(new String[] { "a", "b" });
        nulls("s");
        append(new Box<>(), new Box<String>());
    }
}
