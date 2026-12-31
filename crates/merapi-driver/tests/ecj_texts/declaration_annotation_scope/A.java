@interface Ann {
	String value();
}
@Ann(value = baz())
class A {
	static String baz() { return ""; }
}
