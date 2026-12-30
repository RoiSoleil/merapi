import org.eclipse.jdt.annotation.*;
public class X {
	@SuppressWarnings("null")
	static void create(Object o) {
		@Nullable X x = new @Nullable X();
		if (o instanceof @Nullable String)
			System.out.print("nullable string");
	}
	class Inner {
	}
}
