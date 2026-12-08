class W extends Thread {
    void f() {
        this.nothing(1);
        super.nada("a");
        int x = this.nofield;
        int y = super.nofield2;
        W.this.other();
    }
}
