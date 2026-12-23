class Main {
    static boolean p;
    static int length() { return (null).length(); }
    static Object field = (null).f;
    static Object element = (null)[0];
    static Object parentheses = ((null)).x;
    void m(int n) {
        (null).m(n, "a", null);
        int i = (p ? null : null).length();
        Object o = (switch (n) { default -> null; }).f;
        (null).f = 1;
        (null)[n]++;
        o = (null).a.b;
        o = (null).m().n();
        if ((null).m()) return;
        o = (null).m(y);
    }
}
