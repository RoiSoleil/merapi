class T {
    void m(boolean b) {
        pc.P.wildList(switch (b ? 1 : 2) { case 1 -> Thread::yield; case 2 -> pc.R.ls(); });
    }
}
