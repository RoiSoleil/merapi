import org.eclipse.jdt.annotation.*;
class X {
	@NonNull String @NonNull[] s0 = new @NonNull String @NonNull[0];
	@NonNull String @NonNull[] s1 = new @NonNull String @NonNull[1];
	@NonNull String @NonNull[]@NonNull[] s2 = new @NonNull String @NonNull[2]@NonNull[];
	@NonNull String @NonNull[][] s3 = new @NonNull String @NonNull[1][3];
	@NonNull String @NonNull[][] s5 = new @NonNull String @NonNull[5][];
}
