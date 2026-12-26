class Main<K, V> {
    record T<A>(int i, A a) { }
    Main(int a, boolean b, K k) { }
    void m(boolean x) {
        Main<String, String> d = new Main<>(x, x, "");
        Object o = new Main<>(x, x, "");
        var t = new T<>("", 1);
        take(new T<>("", 1));
    }
    void take(T<Integer> t) { }
}
