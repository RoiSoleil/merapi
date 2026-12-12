class T {
    void m(boolean b) {
        pc.P.wildList(b ? (b ? Thread::yield : pc.R.ls()) : pc.R.ls());
    }
}
