package tests;

class T1 {
    void print(Inner1 inf) {
    }

    class Inner1 {
    }
}

class T2 extends T1 {
    void print() {
        super.print(new Inner2());
    }

    private class Inner2 extends tests.T1$Inner1 {
    }
}
