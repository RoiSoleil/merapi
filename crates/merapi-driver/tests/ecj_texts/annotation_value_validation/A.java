@interface Ann {
	int[] value();
}
@Ann(value = new int[] { 1, 2 })
class A {}
