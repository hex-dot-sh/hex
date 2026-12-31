package sh.hex.start;

import android.app.Activity;
import android.os.Bundle;
import android.util.Log;
import java.io.IOException;
import java.io.InputStream;

/** What Android opens: it starts the program, as SDL does for a game. */
public class Main extends Activity {
    static {
        System.loadLibrary("main");
    }

    /** Runs the program, whose one argument is this number. */
    private static native int start(int bytes);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        int bytes;
        try (InputStream words = getAssets().open("words/one.txt")) {
            bytes = words.available();
        } catch (IOException e) {
            bytes = -1;
        }
        final int found = bytes;
        new Thread(() -> {
            Log.i("hex", "status " + start(found));
            finish();
        }).start();
    }
}
