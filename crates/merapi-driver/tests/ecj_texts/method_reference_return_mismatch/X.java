import java.util.ArrayList;
import java.util.List;
interface I {
	List<String> doit();
}
interface F {
	Integer[] array(int n);
}
class X {
	I i = ArrayList<Integer>::new;
	F f = int[]::new;
}
