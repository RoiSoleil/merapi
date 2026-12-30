import java.util.*;
interface I1 { String apply(List<String> l); }
interface I2 { String apply(ArrayList<String> l); }
interface I3 { String apply(List l); }
interface I4 { String apply(Sub2 s); }
interface I5 { Integer apply(Map.Entry<String, Integer> e); }
interface I6 { String apply(List<? extends Number> l); }
class Base2<T> { int size() { return 0; } }
class Sub2 extends Base2<String> {}
public class X {
	I1 i1 = java.util.List<String>::size;
	I2 i2 = java.util.ArrayList<String>::size;
	I3 i3 = java.util.List::size;
	I4 i4 = Sub2::size;
	I5 i5 = java.util.Map.Entry<String, Integer>::getKey;
	I6 i6 = java.util.List<? extends Number>::size;
}
