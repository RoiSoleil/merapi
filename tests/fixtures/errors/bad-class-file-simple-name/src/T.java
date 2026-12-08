class T extends pb.Outer {
    void f() {
        In.foo();
        In x = null;
        In.foo();
    }

    class U {
        In y;
    }
}
