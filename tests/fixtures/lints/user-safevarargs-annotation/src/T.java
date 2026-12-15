class T {
    @interface SafeVarargs {}

    record R<E>(E... args) {
        @SafeVarargs
        R {
        }
    }

    @SafeVarargs
    static <E> void m(E... a) {}

    @java.lang.SafeVarargs
    static <E> void n(E... a) {}
}
