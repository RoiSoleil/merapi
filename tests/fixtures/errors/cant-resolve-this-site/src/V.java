class V {
    void f() {
        nothing(() -> {});
        nothing(() -> {return;});
        nothing(() -> { int a = 1; });
        nothing(x -> { });
    }
}
