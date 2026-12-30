import org.eclipse.jdt.annotation.*;
class X {
	@NonNull String @NonNull[] a = new @NonNull String @NonNull[0];
	@NonNull String @NonNull[] b = new @NonNull String @NonNull[00];
	@NonNull String @NonNull[] c = new @NonNull String @NonNull[0x0];
	@NonNull String @NonNull[] d = new @NonNull String @NonNull[0_0];
	@NonNull String @NonNull[] e = new @NonNull String @NonNull[(0)];
	@NonNull String @NonNull[] f = new @NonNull String @NonNull[(00)];
	@NonNull String @NonNull[] g = new @NonNull String @NonNull[1-1];
	@NonNull String @NonNull[] h = new @NonNull String @NonNull[-0];
	@NonNull String @NonNull[] i = new @NonNull String @NonNull[1];
	@NonNull String @NonNull[] k = new @NonNull String @NonNull[0x00];
	@NonNull String @NonNull[] l = new @NonNull String @NonNull[+0];
}
