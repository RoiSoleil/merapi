class S {
    <T extends U, U extends T> void m(T t, U u) {
        synchronized (t) {}
        synchronized (u) {}
    }
}
