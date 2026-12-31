@interface Ann {
	String value();
}
@Ann(value = new String() {})
class A {}
