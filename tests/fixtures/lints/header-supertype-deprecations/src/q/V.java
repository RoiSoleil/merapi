package q;
import p.*;
class V extends D2<D3> implements D3 { }
class W extends Object implements D3, D1<D3> { }
class X implements p.D3 {
  D3 f;
  class Y extends D2<D3> implements D3 { }
  enum Z implements D3 { A }
  record R(D3 d) implements D3 { }
}
