import java.io.Serializable; import java.util.*; import java.util.function.*;
public class RenumberedCaptures { interface T<A> extends Supplier<A>, Serializable { }
 static abstract class Base<T> { Base(T value) { } }
 static abstract class First<T> extends Base<T> { First(T value) { super(value); } }
 void m() { List<Function<Integer, Base<Integer>>> all = List.of(
   source -> new First<>(source) { int z; { T<Integer> t = () -> z; } },
   source -> { var k = new Base<Integer>(source) { int y; }; int n = 3 + source; T<Integer> t = () -> k.y; T<Integer> t2 = () -> n + k.y;
     class L { int w; } interface Loc extends Supplier<Integer>, Serializable { Integer get(); } L l = new L(); T<Integer> t3 = () -> l.w + k.y; Loc loc = () -> k.y; return k; }); }
 void n() { var k = new Object() { int y; }; T<Integer> t = () -> k.y; T<Integer> t2 = () -> k.y + 1; }
 public static void main(String[] a) { } }
