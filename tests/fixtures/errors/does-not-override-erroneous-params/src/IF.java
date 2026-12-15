class F1 implements Comparable<Missing> { }
class F2 implements Comparable<F2>, Runnable { public int compareTo(Missing o) { return 0; } public void run() {} }
abstract class F3 implements Runnable { }
class F4 extends F3 { }
class F5 implements java.util.function.Function<String, Missing2> { }
enum F6 implements Runnable { A }
record F7(Missing3 m) implements Runnable { }
class F8 implements Runnable { void run() {} }
class F9 implements Runnable { public int run() { return 0; } }
interface G1<T> { void g(T t); }
class F10 implements G1<Missing4> { public void g(Missing4 m) {} }
class F11 implements G1<String> { public void g(Missing5 m) {} }
