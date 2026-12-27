class Implicit { @Deprecated Implicit() { } @Deprecated Implicit(int x) { } }
class Dd extends Implicit { int x; }
class De extends
   Implicit { }
class Df extends Implicit { Df() { } Df(int a) { super(); } Df(long a) { this(); } Df(char c) { super(1); } }
/** d */ @SuppressWarnings("x") public final class Dg extends Implicit { Object o = new Implicit() { }; Object p = new Implicit(1) { int z; }; static class Dh extends Implicit { } enum Di { A, B(1) { }; @Deprecated Di() { } @Deprecated Di(int x) { } } }
