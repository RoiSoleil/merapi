import java.util.ArrayList;
import java.util.List;
interface I {
	List<String> doit();
}
interface F {
	CharSequence apply(Sub s);
}
class Base {
	Integer size() { return 1; }
}
class Sub extends Base {}
public class X {
	I i = java.util.ArrayList<Integer>::new;
	F f = Sub::size;
}
