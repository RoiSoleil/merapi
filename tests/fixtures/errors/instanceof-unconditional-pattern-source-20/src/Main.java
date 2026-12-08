class Main {
    void m(String str, CharSequence cs) {
        if (!(str instanceof String s1)) {
            throw new AssertionError();
        }
        if (cs instanceof CharSequence s2) {
            System.out.println(s2);
        }
    }
}
