class A { void f() { } int g; static void s() { } A h() { return this; }
 void m(A a) { a.f().f(); f().f(); s().g(); a.f().g = 1; int x = a.f().g; a.f().toString(); String s = a.f().toString(); a.h().f().f().f(); (a.f()).f(); Object o = a.f().getClass(); int l = a.f().length; System.out.println(a.f().x); a.f()[0] = 1; int z = a.f() + 1; if (a.f()) { } a.f()++; Object p = a.f(); o = a.f(); for (Object q : a.f()) { } synchronized (a.f()) { } throw a.f(); }
 void n(A a) { String s = "a" + a.f(); Object o = (Object) a.f(); boolean b = a.f() == null; b = a.f() instanceof A; a.m(a.f()); new A().f().f(1); var v = a.f(); int[] i = { a.f() }; int k = i[a.f()]; assert a.f(); a.f().new B(); }
 int q() { return f(); } Object w() { return f().g; } void t() { return f(); } }
