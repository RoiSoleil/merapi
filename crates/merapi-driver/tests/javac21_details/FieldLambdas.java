import java.util.function.*;
class Fl { Runnable a = () -> { class A { } new Object() { }; }; static Runnable b = () -> { class B { } new Object() { }; };
 { Runnable c = () -> { class C { } new Object() { }; }; class X { } new Object() { }; } static { Runnable d = () -> { class D { } new Object() { }; }; class Y { } }
 Fl() { } Fl(int x) { Runnable e = () -> { class E { } new Object() { }; }; } Supplier<Runnable> h = () -> () -> { class H { } }; }
interface Fi { Runnable a = () -> { class A { } new Object() { }; }; }
enum Fe { P(() -> { class A { } }), Q { Runnable r = () -> { }; }; Fe(Runnable r) { } Fe() { } Runnable z = () -> { class C { } }; }
record Fr2(int q) { static Runnable a = () -> { class A { } }; Fr2 { Runnable b = () -> { class B { } }; } }
class Fg { Runnable a = () -> { class A { } }; }
enum Fm { P; Runnable z = () -> { class C { } }; }
enum Fn { P, Q(1); Fn() { } Fn(int a) { } Runnable z = () -> { class C { } }; }
enum Fo { P; Fo() { Runnable z = () -> { class C { } }; class D { } } }
class Fp { class In { Runnable z = () -> { class C { } }; In() { } In(int q) { } } }
class Fb { void m() { class M { Runnable z = () -> { }; } class N { { Runnable z = () -> { class C { } }; } } Object q = new Object() { Runnable z = () -> { }; { Runnable y = () -> { }; } }; } }
class Fs { interface SR extends Runnable, java.io.Serializable { } SR a = () -> { }; void m() { class L { SR z = () -> { }; } new Object() { SR z = () -> { }; }; } }
