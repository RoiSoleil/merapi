import org.eclipse.jdt.annotation.*;
import java.util.List;
class X {
	void f(@Nullable String s1, List<String> list) {
		for (@NonNull Object y : list) {
		}
		@Nullable String s2 = null;
		@NonNull var s3 = s2;
	}
}
