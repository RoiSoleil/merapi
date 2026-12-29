class PrologueClasses { void m() { System.out.print("m "); }
 class A { A() { this(() -> { class L { void g() { m(); } } new L().g(); }); } A(Runnable r) { r.run(); } }
 class B { B() { this(() -> { class L { } new L(); }); } B(Runnable r) { r.run(); } }
 class C { C(int i) { this(() -> { class L { int z = i; } new L(); }); } C(Runnable r) { r.run(); } }
 class D { D(int i) { this(() -> { new Object() { int z = i; { m(); } }; }); } D(Runnable r) { r.run(); } }
 class E { E() { this(() -> { class L { class K { } } new L().new K(); }); } E(Runnable r) { r.run(); } }
 public static void main(String[] a) { PrologueClasses o = new PrologueClasses(); Runnable[] t = { () -> o.new A(), () -> o.new B(), () -> o.new C(1), () -> o.new D(1), () -> o.new E() }; for (Runnable r : t) try { r.run(); System.out.println("ok"); } catch (Throwable e) { System.out.println(e.getClass()); } } }
