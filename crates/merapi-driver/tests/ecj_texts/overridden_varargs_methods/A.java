interface I { <T> void foo(T... p); }
abstract class AA { public abstract void foo(Object[] p); public void baz(Object[] p) {} }
abstract class B extends AA implements I {}
class A { void t(B b, I i) { i.foo("a", "b"); b.foo("a", "b"); } }
interface D { default <T> void foo(T... p) {} } abstract class A2 { public void foo(Object[] p) {} } abstract class C extends A2 implements D {} abstract class E implements I { public void foo(Object[] p) {} } class Y { void t(C c, E e, Object[] a) { c.foo("a", "b"); c.foo(a); c.foo(new String[0]); e.foo("a", "b"); } }
