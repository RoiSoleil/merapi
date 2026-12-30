import java.util.List;
import java.util.Map;
class A {
	record a(int i) { }
	record b() { return; }
	static record c(int i) { if (i > 0) return null; }
	record[] d(int i) { }
	record[][] e(int i)[] { return; }
	List<record> f() { }
	Map.Entry<String, ? extends record> g() { }
	a.record h() { }
	sealed i() { }
	permits[] j() { return; }
	yield k() { }
	record l(boolean b) { do { if (b) break; } while (true); }
	Object m = new Object() { record n() { } };
	void o() { class B { record p() { } } }
}
interface C {
	default record a(int i) { }
	static record b() { }
	record c();
}
