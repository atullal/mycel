package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import java.io.File;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

public final class FirstConnectionTest {
    @Rule public final TemporaryFolder temp = new TemporaryFolder();

    @Test
    public void inspectingAnEmptyInstallNeverCreatesAProfile() throws Exception {
        File root = new File(temp.getRoot(), "mycel");
        assertTrue(FirstConnection.needsChoice(root));
        assertFalse(root.exists());
        assertTrue(root.mkdir());
        assertTrue(new File(root, ".native-session").createNewFile());
        assertTrue(FirstConnection.needsChoice(root));
    }

    @Test
    public void upgradesAndRecoveredProfilesKeepTheirExistingPolicy() throws Exception {
        File original = temp.newFolder("original");
        assertTrue(new File(original, "mycel.redb").createNewFile());
        assertFalse(FirstConnection.needsChoice(original));
        File restored = temp.newFolder("restored");
        assertTrue(new File(restored, "active-recovered-profile").createNewFile());
        assertFalse(FirstConnection.needsChoice(restored));
    }

    @Test
    public void noImplicitInternetFallback() {
        assertFalse(FirstConnection.validMode(null));
        assertFalse(FirstConnection.validMode(""));
        assertFalse(FirstConnection.validMode("local"));
        assertTrue(FirstConnection.validMode("lan"));
        assertTrue(FirstConnection.validMode("internet"));
    }

    @Test
    public void invitationRoutingPreservesCaseAndPurpose() {
        assertTrue(GroupInvitations.isGroupCode("MG1-ExamPle"));
        assertTrue(GroupInvitations.isGroupCode("MR1-ExAmplE"));
        assertFalse(GroupInvitations.isGroupCode("ML1-ExamPle"));
        assertFalse(GroupInvitations.isGroupCode("mg1-Example"));
        assertFalse(GroupInvitations.isGroupCode("mycel:Example"));
    }
}
