@interface Ann { int m(); }
class A {
    @Ann(m=foo)
    Missing foo;
    @Ann(m=zzz)
    static final int zzz = 0;
}
