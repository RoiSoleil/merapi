package p;
public class Outer {
  class Inner {
    Inner(Missing Outer.this) {}
    Inner(Outer Missing.this, int a) {}
    Inner(Outer p.Outer.this, long a) {}
    Inner(Outer q.Outer.this, short a) {}
    void m(Missing this) {}
    void n(Inner Missing.this) {}
    void o(Inner p.Outer.Inner.this) {}
    void q(Missing Outer.this) {}
  }
  Outer(Missing this) {}
  Outer(Outer this, int x) {}
}
