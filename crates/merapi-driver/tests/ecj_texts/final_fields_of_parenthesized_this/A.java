class A {
    final int a;
    int b;

    A(int v) {
        (this).a = v;
        (this).b = v;
    }

    A() {
        this.a = 1;
    }
}

class B {
    final int c;

    {
        ((this)).c = 1;
    }
}
