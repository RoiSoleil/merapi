class T {
    void m(boolean b) {
        pc.P.wildList(b ? null : Thread::yield);
    }
}
