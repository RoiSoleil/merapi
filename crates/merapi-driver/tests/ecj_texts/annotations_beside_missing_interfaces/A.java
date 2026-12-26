import java.util.*;

@interface Q { }
abstract class A implements Undefd, Q { }
abstract class B implements Q, Undefd { }
interface C extends Undefd, Runnable, Q { }
enum D implements Undefd, Q { A; }
record F() implements Undefd<String>, Q { }
class G { void m() { abstract class Z implements a.Undefd, Q { } } }
abstract class H implements String, Q { }
abstract class I implements Map.Undefd, List<Undefd>, Q { }
abstract class J implements Runnable, Undefd { }
