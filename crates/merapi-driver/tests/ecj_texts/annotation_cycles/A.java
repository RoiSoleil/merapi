public @interface A {
	B b();
}
@interface B {
	A a();
}
