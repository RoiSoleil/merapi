class Main {
    static final boolean T = true;

    static void test(String s, Integer i) {
        System.out.println((String) (T ? null : s) == null ? 1 : 2);
        if ((String) (T ? null : s) != null) System.out.println(3); else System.out.println(4);
        System.out.println((Object) (T ? null : s) == null ? 5 : 6);
        System.out.println((CharSequence) (T ? null : s) == null ? 7 : 8);
        System.out.println((Integer) (T ? null : i) == null ? 9 : 10);
        CharSequence c = (CharSequence) (T ? null : s);
        String d = (String) (T ? null : s);
        System.out.println(c == d);
        System.out.println((String) (T ? s : null) == null ? 11 : 12);
    }

    public static void main(String[] args) {
        test("s", 1);
    }
}
