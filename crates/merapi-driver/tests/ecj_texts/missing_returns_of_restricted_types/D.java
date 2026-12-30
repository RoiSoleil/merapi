abstract class D {
	record a() { return null; }
	record b() { throw new Error(); }
	record c() { while (true) { } }
	abstract record d();
	native record e();
}
