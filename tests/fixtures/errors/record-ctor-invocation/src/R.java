class RT {
    record A(int x) {
        A(int x) {
            super();
            this.x = x;
        }
    }
    record B(int x) {
        public B {
            super();
        }
    }
    record C(int x) {
        C(int x) {
            this.x = x;
            super();
        }
    }
    record D(int x) {
        D(int x) {
            this(x, 0);
        }
        D(int x, int y) {
            this.x = x;
        }
    }
}
