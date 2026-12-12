class T {
    void m(boolean b) {
        pc.P.wildList(b ? pc.R.ls() : Thread::yield);
    }
}
