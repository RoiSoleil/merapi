import org.eclipse.jdt.annotation.*;
import java.util.List;
class X {
	@NonNull int[][] ints = new int[3][4];
	@NonNull int test1() { return 1; }
	void test2(@Nullable boolean[][] bools) {
		@Nullable boolean[][] bools2 = bools;
	}
	@NonNull void foo() {}
	List<@NonNull int[]> intslist;
	void bar(@NonNull int[] a) {}
	void lambda() { Runnable r = null; }
}
