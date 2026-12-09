class U<T> {
    static class St { class In { } }
    U<String>.St a;
    U<String>.St.In b;
    void m() { U<String>.St c = null; }
}
