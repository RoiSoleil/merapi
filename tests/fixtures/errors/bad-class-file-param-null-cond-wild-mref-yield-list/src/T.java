class T {
    void m(boolean b) {
        pc.P.wildList(b ? Thread::yield : pc.R.ls());
    }
}
