import org.eclipse.jdt.annotation.*;
class X {
	enum E { A }
	@Nullable static E value() { return null; }
	void m() {
		switch (value()) {
		}
		@Nullable E e = value();
		switch (e) {
		}
	}
}
