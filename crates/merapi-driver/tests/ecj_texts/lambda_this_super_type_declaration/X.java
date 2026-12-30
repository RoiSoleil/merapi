import java.util.function.Supplier;
class E {
	E(Supplier<Object> f) {}
}
class G extends E {
	G() { this(() -> { class Z {} return new Z(); }); }
	G(Supplier<Object> f) { super(f); }
}
class H extends E {
	H() { super(() -> { Runnable r = () -> { class Z {} new Z(); }; return null; }); }
	H(Supplier<Object> f) { super(f); }
}
class I extends E {
	I() { super(() -> { class Z { Z z; } return new Object(); }); }
	I(Supplier<Object> f) { super(f); }
}
class X {}
