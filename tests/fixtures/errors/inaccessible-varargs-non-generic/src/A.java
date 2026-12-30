import p1.B;

class InaccessibleVarargsNonGeneric {
    {
        B b = new B();
        b.foo1(new B(), new B());
        b.foo2(new B(), new B());
        b.foo3(null, null);
    }
}
