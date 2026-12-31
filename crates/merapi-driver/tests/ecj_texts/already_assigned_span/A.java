class A {
    int a;
    A(int a) { this.a = a; }
    int returnA() { return a; }
    void foo() {
        final int abc;
        abc = new A(abc = 2).returnA();
    }
}
